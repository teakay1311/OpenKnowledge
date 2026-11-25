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
            .take(MAX_DOCUMENT_XML_BYTES)
            .read_to_end(&mut xml_bytes)
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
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

    let mut in_table = false;
    let mut current_table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row_cells: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell_buf = String::new();

    let mut in_para = false;
    let mut para_buf = String::new();
    let mut para_heading_level: Option<u8> = None;
    let mut para_is_list = false;
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    b"tbl" => {
                        in_table = true;
                        current_table_rows.clear();
                    }
                    b"tr" if in_table => {
                        current_row_cells.clear();
                    }
                    b"tc" if in_table => {
                        in_cell = true;
                        cell_buf.clear();
                    }
                    b"p" if !in_cell => {
                        in_para = true;
                        para_buf.clear();
                        para_heading_level = None;
                        para_is_list = false;
                    }
                    b"t" => in_text = true,
                    b"numPr" if in_para => para_is_list = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                if local == b"pStyle" && in_para {
                    for attr in e.attributes().flatten() {
                        if local_name(attr.key.as_ref()) == b"val" {
                            let val = String::from_utf8_lossy(&attr.value).to_ascii_lowercase();
                            if let Some(rest) = val.strip_prefix("heading") {
                                if let Ok(lvl) = rest.parse::<u8>() {
                                    para_heading_level = Some(lvl.clamp(1, 6));
                                }
                            } else if val == "title" {
                                para_heading_level = Some(1);
                            }
                        }
                    }
                } else if local == b"br" && in_para {
                    para_buf.push('\n');
                }
            }
            Ok(Event::Text(e)) if in_text => {
                if let Ok(txt) = e.unescape() {
                    if in_cell {
                        if !cell_buf.is_empty() && !cell_buf.ends_with(' ') {
                            cell_buf.push(' ');
                        }
                        cell_buf.push_str(&txt);
                    } else if in_para {
                        para_buf.push_str(&txt);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name();
                let local = local_name(name.as_ref());
                match local {
                    b"t" => in_text = false,
                    b"tc" if in_cell => {
                        current_row_cells.push(cell_buf.trim().nfc().collect());
                        in_cell = false;
                    }
                    b"tr" if in_table => {
                        if !current_row_cells.is_empty() {
                            current_table_rows.push(current_row_cells.clone());
                        }
                    }
                    b"tbl" if in_table => {
                        in_table = false;
                        if current_table_rows.len() >= 2 {
                            let cols = current_table_rows[0].clone();
                            let col_count = cols.len();
                            let rows: Vec<Vec<String>> = current_table_rows[1..]
                                .iter()
                                .map(|r| {
                                    let mut row = r.clone();
                                    row.resize(col_count, String::new());
                                    row
                                })
                                .collect();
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
                                unresolved_reason: None,
                            });
                            order += 1;
                        }
                    }
                    b"p" if in_para && !in_cell => {
                        in_para = false;
                        let norm: String = para_buf.trim().nfc().collect();
                        if !norm.is_empty() {
                            let block_id = format!("docx-p-{}", order);
                            let len = norm.len();
                            let kind = if para_heading_level.is_some() {
                                BlockKind::Heading
                            } else if para_is_list {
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
                                level: para_heading_level,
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
        warnings: Vec::new(),
    })
}

fn local_name(raw: &[u8]) -> &[u8] {
    match raw.iter().rposition(|&b| b == b':') {
        Some(pos) => &raw[pos + 1..],
        None => raw,
    }
}
