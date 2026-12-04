use crate::domain::types::{DomainError, SourceLocator};
use crate::infra::extractors::{BlockKind, DocumentFormat, ExtractedBlock, ExtractedDocument};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

const MAX_ZIP_ENTRIES: usize = 20_000;
const MAX_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB cap (Spec B §7.3)
const MAX_DOCUMENT_XML_BYTES: u64 = 64 * 1024 * 1024;

/// Bounded OOXML DOCX extractor: validates archive limits & path traversal before XML parsing,
/// rejects DTD/XXE, extracts heading hierarchy, paragraphs with UTF-8 offsets, and tables.
pub fn extract_docx(path: &Path, display_name: &str) -> Result<ExtractedDocument, DomainError> {
    let file = File::open(path)
        .map_err(|e| DomainError::new("SOURCE_NOT_FOUND", e.to_string(), false))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| DomainError::new("UNSUPPORTED_FORMAT", format!("corrupt DOCX zip: {e}"), false))?;

    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(DomainError::new(
            "UNSUPPORTED_FORMAT",
            "DOCX archive exceeds safe entry limit",
            false,
        ));
    }

    let mut total_uncompressed: u64 = 0;
    let mut has_document_xml = false;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| DomainError::new("UNSUPPORTED_FORMAT", e.to_string(), false))?;
        let name = entry.name();
        if name.starts_with('/')
            || name.contains("..")
            || name.contains('\\')
            || name.contains('\0')
        {
            return Err(DomainError::new(
                "UNSUPPORTED_FORMAT",
                "DOCX archive contains unsafe traversal path",
                false,
            ));
        }
        total_uncompressed = total_uncompressed.saturating_add(entry.size());
        if total_uncompressed > MAX_UNCOMPRESSED_BYTES {
            return Err(DomainError::new(
                "UNSUPPORTED_FORMAT",
                "DOCX uncompressed size exceeds safety limit",
                false,
            ));
        }
        if name == "word/document.xml" {
            has_document_xml = true;
        }
    }

    if !has_document_xml {
        return Err(DomainError::new(
            "UNSUPPORTED_FORMAT",
            "DOCX missing word/document.xml",
            false,
        ));
    }

    let mut xml_bytes = Vec::new();
    {
        let doc_entry = archive
            .by_name("word/document.xml")
            .map_err(|e| DomainError::new("UNSUPPORTED_FORMAT", e.to_string(), false))?;
        doc_entry
            .take(MAX_DOCUMENT_XML_BYTES + 1)
            .read_to_end(&mut xml_bytes)
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
        if xml_bytes.len() as u64 > MAX_DOCUMENT_XML_BYTES {
            return Err(DomainError::new(
                "UNSUPPORTED_FORMAT",
                "DOCX word/document.xml exceeds safety size limit",
                false,
            ));
        }
    }

    let xml_str = String::from_utf8(xml_bytes)
        .map_err(|_| DomainError::new("UNSUPPORTED_FORMAT", "DOCX XML is not valid UTF-8", false))?;
    // Guard against DTD / XXE
    if xml_str.contains("<!DOCTYPE") || xml_str.contains("<!ENTITY") {
        return Err(DomainError::new(
            "UNSUPPORTED_FORMAT",
            "DOCX XML contains forbidden DTD/ENTITY declaration",
            false,
        ));
    }

    let mut reader = Reader::from_str(&xml_str);
    reader.config_mut().trim_text(false);

    let mut blocks = Vec::new();
    let mut order = 0usize;

    let mut table_depth: usize = 0;
    let mut grid_width = 0usize;
    let mut cell_span = 1usize;
    let mut grid_unrepresentable = false;
    let mut padding_remaining = MAX_PADDED_TABLE_CELLS;
    let mut warnings = Vec::new();
    let mut current_table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row_cells: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell_buf = String::new();

    #[derive(Default)]
    struct ParaState {
        buf: String,
        heading_level: Option<u8>,
        is_list: bool,
    }
    let mut para_stack: Vec<ParaState> = Vec::new();
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                if table_depth == 1 {
                    read_table_width(e, local, in_cell, &mut grid_width, &mut cell_span, &mut current_row_cells, &mut padding_remaining, &mut grid_unrepresentable);
                }
                match local {
                    b"tbl" => {
                        if table_depth == 0 {
                            current_table_rows.clear();
                            grid_width = 0;
                            grid_unrepresentable = false;
                        }
                        table_depth += 1;
                    }
                    b"tr" if table_depth == 1 => {
                        current_row_cells.clear();
                    }
                    b"tc" if table_depth == 1 => {
                        in_cell = true;
                        cell_buf.clear();
                        cell_span = 1;
                    }
                    b"p" if in_cell => {
                        if !cell_buf.is_empty() && !cell_buf.ends_with(' ') && !cell_buf.ends_with('\n') {
                            cell_buf.push(' ');
                        }
                    }
                    b"p" if !in_cell && table_depth == 0 => {
                        para_stack.push(ParaState::default());
                    }
                    b"pStyle" => {
                        if let Some(top) = para_stack.last_mut() {
                            for attr in e.attributes().flatten() {
                                if local_name(attr.key.as_ref()) == b"val" {
                                    let val = String::from_utf8_lossy(&attr.value).to_ascii_lowercase();
                                    if let Some(rest) = val.strip_prefix("heading") {
                                        if let Ok(lvl) = rest.parse::<u8>() {
                                            top.heading_level = Some(lvl.clamp(1, 6));
                                        }
                                    } else if val == "title" {
                                        top.heading_level = Some(1);
                                    }
                                }
                            }
                        }
                    }
                    b"t" => in_text = true,
                    b"numPr" => {
                        if let Some(top) = para_stack.last_mut() {
                            top.is_list = true;
                        }
                    }
                    b"br" => {
                        if in_cell {
                            if !cell_buf.is_empty() && !cell_buf.ends_with(' ') && !cell_buf.ends_with('\n') {
                                cell_buf.push(' ');
                            }
                        } else if let Some(top) = para_stack.last_mut() {
                            top.buf.push('\n');
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                if table_depth == 1 {
                    read_table_width(e, local, in_cell, &mut grid_width, &mut cell_span, &mut current_row_cells, &mut padding_remaining, &mut grid_unrepresentable);
                    if local == b"tc" {
                        current_row_cells.push(String::new());
                    }
                }
                if local == b"pStyle" {
                    if let Some(top) = para_stack.last_mut() {
                        for attr in e.attributes().flatten() {
                            if local_name(attr.key.as_ref()) == b"val" {
                                let val = String::from_utf8_lossy(&attr.value).to_ascii_lowercase();
                                if let Some(rest) = val.strip_prefix("heading") {
                                    if let Ok(lvl) = rest.parse::<u8>() {
                                        top.heading_level = Some(lvl.clamp(1, 6));
                                    }
                                } else if val == "title" {
                                    top.heading_level = Some(1);
                                }
                            }
                        }
                    }
                } else if local == b"br" {
                    if in_cell {
                        if !cell_buf.is_empty() && !cell_buf.ends_with(' ') && !cell_buf.ends_with('\n') {
                            cell_buf.push(' ');
                        }
                    } else if let Some(top) = para_stack.last_mut() {
                        top.buf.push('\n');
                    }
                }
            }
            Ok(Event::Text(e)) if in_text => {
                if let Ok(txt) = e.unescape() {
                    if in_cell {
                        cell_buf.push_str(&txt);
                    } else if let Some(top) = para_stack.last_mut() {
                        top.buf.push_str(&txt);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    b"t" => in_text = false,
                    b"tc" if in_cell && table_depth == 1 => {
                        current_row_cells.push(cell_buf.trim().nfc().collect());
                        if cell_span > 1 {
                            grid_unrepresentable |= !pad_row(&mut current_row_cells, cell_span - 1, &mut padding_remaining);
                        }
                        in_cell = false;
                    }
                    b"tr" if table_depth == 1 => {
                        if !current_row_cells.is_empty() {
                            current_table_rows.push(std::mem::take(&mut current_row_cells));
                        }
                    }
                    b"tbl" if table_depth > 0 => {
                        table_depth -= 1;
                        if table_depth == 0 && !current_table_rows.is_empty() {
                            let used_width = current_table_rows.iter().map(Vec::len).max().unwrap_or(0);
                            let width = grid_width.max(used_width);
                            let needed = current_table_rows.iter().map(|row| width - row.len()).sum::<usize>();
                            let row_is_short = current_table_rows.iter().any(|row| row.len() < width);
                            let grid_padded = row_is_short;
                            if width <= MAX_LOGICAL_COLUMNS && needed <= padding_remaining {
                                for row in &mut current_table_rows {
                                    let _ = pad_row(row, width - row.len(), &mut padding_remaining);
                                }
                            } else {
                                grid_unrepresentable = true;
                            }
                            if grid_padded || grid_unrepresentable {
                                warnings.push(if grid_unrepresentable {
                                    format!("Bảng {} có lưới cột vượt giới hạn an toàn, đã giữ nội dung đọc được.", order + 1)
                                } else {
                                    format!("Bảng {} có lưới cột lệch, đã căn lại mà không mất ô nội dung.", order + 1)
                                });
                            }
                            let mut rows = std::mem::take(&mut current_table_rows).into_iter();
                            let cols = rows.next().unwrap_or_default();
                            let rows = rows.collect::<Vec<_>>();
                            let summary_text = format!(
                                "{} | {}",
                                cols.join(" | "),
                                rows.iter().map(|r| r.join(" | ")).collect::<Vec<_>>().join("\n")
                            );
                            let block_id = format!("docx-tbl-{}", order);
                            let len = summary_text.len();
                            blocks.push(ExtractedBlock {
                                id: block_id.clone(),
                                order,
                                kind: BlockKind::Table,
                                level: None,
                                ordered_list: false,
                                raw_text: summary_text.clone(),
                                normalized_text: summary_text,
                                list_items: Vec::new(),
                                table_columns: cols,
                                table_rows: rows,
                                locator: SourceLocator::TextBlock {
                                    block_id,
                                    start_byte: 0,
                                    end_byte: len,
                                },
                                confidence: 1.0,
                                ocr_derived: false,
                                unresolved_reason: grid_unrepresentable.then(|| "docx_table_grid_inconsistent".into()),
                            });
                            order += 1;
                        }
                    }
                    b"p" if !in_cell && !para_stack.is_empty() => {
                        let popped = para_stack.pop().unwrap();
                        if let Some(parent) = para_stack.last_mut() {
                            let nested = popped.buf.trim();
                            if !nested.is_empty() {
                                if !parent.buf.is_empty() && !parent.buf.ends_with(char::is_whitespace) {
                                    parent.buf.push(' ');
                                }
                                parent.buf.push_str(nested);
                                parent.buf.push(' ');
                            }
                        } else {
                            let norm: String = popped.buf.trim().nfc().collect();
                            if !norm.is_empty() {
                                let block_id = format!("docx-p-{}", order);
                                let len = norm.len();
                                let kind = if popped.heading_level.is_some() {
                                    BlockKind::Heading
                                } else if popped.is_list {
                                    BlockKind::List
                                } else {
                                    BlockKind::Paragraph
                                };
                                let list_items = if kind == BlockKind::List {
                                    vec![norm.clone()]
                                } else {
                                    Vec::new()
                                };
                                blocks.push(ExtractedBlock {
                                    id: block_id.clone(),
                                    order,
                                    kind,
                                    level: popped.heading_level,
                                    ordered_list: false,
                                    raw_text: norm.clone(),
                                    normalized_text: norm,
                                    list_items,
                                    table_columns: Vec::new(),
                                    table_rows: Vec::new(),
                                    locator: SourceLocator::TextBlock {
                                        block_id,
                                        start_byte: 0,
                                        end_byte: len,
                                    },
                                    confidence: 1.0,
                                    ocr_derived: false,
                                    unresolved_reason: None,
                                });
                                order += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(DomainError::new(
                    "UNSUPPORTED_FORMAT",
                    format!("malformed DOCX XML: {e}"),
                    false,
                ));
            }
            _ => {}
        }
    }

    Ok(ExtractedDocument {
        format: DocumentFormat::Docx,
        display_name: display_name.to_string(),
        page_count: None, // Never fabricate page numbers for DOCX (Spec H §2)
        blocks,
        warnings,
    })
}

const MAX_LOGICAL_COLUMNS: usize = 1024;
const MAX_PADDED_TABLE_CELLS: usize = 65_536;

fn read_table_width(
    e: &quick_xml::events::BytesStart<'_>,
    name: &[u8],
    in_cell: bool,
    grid_width: &mut usize,
    cell_span: &mut usize,
    row: &mut Vec<String>,
    padding_remaining: &mut usize,
    warning: &mut bool,
) {
    if name == b"gridCol" {
        if *grid_width < MAX_LOGICAL_COLUMNS {
            *grid_width += 1;
        } else {
            *warning = true;
        }
        return;
    }
    let span = name == b"gridSpan" && in_cell;
    let padding = name == b"gridBefore" && !in_cell;
    if !span && !padding {
        return;
    }
    let value = e.attributes().flatten().find(|attr| local_name(attr.key.as_ref()) == b"val")
        .and_then(|attr| std::str::from_utf8(&attr.value).ok()?.parse::<usize>().ok());
    if let Some(value) = value.filter(|v| *v <= MAX_LOGICAL_COLUMNS && (!span || *v > 0)) {
        if span {
            *cell_span = value;
        } else {
            *warning |= !pad_row(row, value, padding_remaining);
        }
    } else {
        *warning = true;
    }
}

fn pad_row(row: &mut Vec<String>, extra: usize, remaining: &mut usize) -> bool {
    let width = row.len() + extra;
    if width > MAX_LOGICAL_COLUMNS || extra > *remaining {
        return false;
    }
    row.resize(width, String::new());
    *remaining -= extra;
    true
}

fn local_name(raw: &[u8]) -> &[u8] {
    match raw.iter().rposition(|&b| b == b':') {
        Some(pos) => &raw[pos + 1..],
        None => raw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::{write::SimpleFileOptions, ZipWriter};

    #[test]
    fn docx_merge_must_not_discard_trailing_cells() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("merged.docx");
        let mut doc = ZipWriter::new(std::fs::File::create(&path).unwrap());
        doc.start_file("[Content_Types].xml", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#).unwrap();
        doc.start_file("_rels/.rels", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#).unwrap();
        doc.start_file("word/document.xml", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Reference data</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>Viet Nam</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Ha Noi</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl></w:body></w:document>"#).unwrap();
        doc.finish().unwrap();
        let result = extract_docx(&path, "merged.docx").unwrap();
        let table = &result.blocks[0];
        assert_eq!(table.table_columns, ["Reference data", ""]);
        assert_eq!(table.table_rows[0], ["Viet Nam", "Ha Noi"]);
        assert!(table.unresolved_reason.is_none());
        assert!(result.warnings.is_empty(), "a spanning cell that fits the grid needs no review warning");
    }

    #[test]
    fn docx_uneven_rows_are_padded_without_becoming_unresolved() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("uneven.docx");
        let mut doc = ZipWriter::new(std::fs::File::create(&path).unwrap());
        doc.start_file("[Content_Types].xml", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#).unwrap();
        doc.start_file("_rels/.rels", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#).unwrap();
        doc.start_file("word/document.xml", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:tbl><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Capital</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>Viet Nam</w:t></w:r></w:p></w:tc></w:tr>
</w:tbl></w:body></w:document>"#).unwrap();
        doc.finish().unwrap();
        let result = extract_docx(&path, "uneven.docx").unwrap();
        let table = &result.blocks[0];
        assert_eq!(table.table_columns, ["Name", "Capital"]);
        assert_eq!(table.table_rows[0], ["Viet Nam", ""]);
        assert!(table.unresolved_reason.is_none());
        assert!(!result.warnings.is_empty());
    }

    #[test]
    fn docx_grid_beyond_safe_limits_is_unresolved() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("oversized.docx");
        let mut doc = ZipWriter::new(std::fs::File::create(&path).unwrap());
        doc.start_file("[Content_Types].xml", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#).unwrap();
        doc.start_file("_rels/.rels", SimpleFileOptions::default()).unwrap();
        doc.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#).unwrap();
        doc.start_file("word/document.xml", SimpleFileOptions::default()).unwrap();
        let header = format!("<w:tr><w:tc><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:tc></w:tr>", "x".repeat(4096));
        let grid = "<w:gridCol w:w=\"2000\"/>"
            .repeat(super::MAX_LOGICAL_COLUMNS + 1);
        let xml = format!(
            "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>\n<w:tbl><w:tblGrid>{grid}</w:tblGrid>\n{header}\n<w:tr><w:tc><w:p><w:r><w:t>Body</w:t></w:r></w:p></w:tc></w:tr>\n</w:tbl></w:body></w:document>"
        );
        doc.write_all(xml.as_bytes()).unwrap();
        doc.finish().unwrap();
        let result = extract_docx(&path, "oversized.docx").unwrap();
        let table = &result.blocks[0];
        assert_eq!(table.unresolved_reason.as_deref(), Some("docx_table_grid_inconsistent"));
        assert!(!result.warnings.is_empty());
    }
}
