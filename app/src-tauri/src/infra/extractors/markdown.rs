use crate::domain::types::{DomainError, SourceLocator};
use crate::infra::extractors::{BlockKind, DocumentFormat, ExtractedBlock, ExtractedDocument};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// Markdown AST extractor via `pulldown-cmark` (Spec B §3, IV3-15):
/// Preserves headings, lists, tables, fenced code blocks as inert text, quotes, and UTF-8 byte ranges.
/// Never fetches external images/links; raw HTML is ignored/inert.
const MAX_MARKDOWN_BYTES: u64 = 64 * 1024 * 1024;

const MAX_TABLE_COLUMNS: usize = 1024;
const MAX_TABLE_CELLS: usize = 65536;

fn table_cost(width: usize, rows: usize, remaining: usize) -> Option<usize> {
    let cells = width.checked_mul(rows)?;
    (width <= MAX_TABLE_COLUMNS && cells <= remaining).then_some(cells)
}

// GFM parsing itself pads sparse rows while building its tree. Inspect paragraph
// extents with table support disabled before handing the document to that parser.
fn bounded_table_input(raw: &str) -> (Cow<'_, str>, BTreeMap<usize, Range<usize>>) {
    let mut rejected = BTreeMap::new();
    let mut remaining = MAX_TABLE_CELLS;
    if !raw.contains('|') { return (Cow::Borrowed(raw), rejected); }
    for (event, range) in Parser::new(raw).into_offset_iter() {
        if !matches!(event, Event::Start(Tag::Paragraph | Tag::Heading { .. })) { continue; }
        let mut lines = raw[range.clone()].split_inclusive('\n');
        let mut start = range.start;
        let Some(mut head) = lines.next() else { continue; };
        while let Some(line) = lines.next() {
            let delimiter = line.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '>').trim_end();
            if head.contains('|') && delimiter.contains('|') && delimiter.contains('-') {
                let mut width = 0;
                let separator = delimiter.strip_prefix('|').unwrap_or(delimiter);
                let separator = separator.strip_suffix('|').unwrap_or(separator);
                if separator.split('|').all(|col| {
                    width += 1;
                    col.contains('-') && col.bytes().all(|c| matches!(c, b'-' | b':' | b' '))
                }) {
                    // For ordinary tables let the GFM parser decide whether the syntax matches.
                    // The two-line header probe cannot expand a sparse body.
                    let header_end = start + head.len() + line.len();
                    let header = &raw[start..header_end];
                    if Parser::new_ext(header, Options::ENABLE_TABLES).any(|e| matches!(e, Event::Start(Tag::Table(_)))) {
                        let rows = 1 + lines.count();
                        if let Some(cost) = table_cost(width, rows, remaining) { remaining -= cost; }
                        else { rejected.insert(start, start..range.end); }
                        break;
                    }
                }
            }
            start += head.len();
            head = line;
        }
    }
    if rejected.is_empty() { return (Cow::Borrowed(raw), rejected); }
    let mut bytes = raw.as_bytes().to_vec();
    for range in rejected.values() {
        // Preserve byte offsets and line boundaries in the surrounding Markdown.
        for b in &mut bytes[range.clone()] { if *b != b'\n' && *b != b'\r' { *b = b' '; } }
        bytes[range.start] = b'x';
    }
    (Cow::Owned(String::from_utf8(bytes).expect("masked complete UTF-8 ranges")), rejected)
}

pub fn extract_markdown(path: &Path, display_name: &str) -> Result<ExtractedDocument, DomainError> {
    let meta = fs::metadata(path)
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
    if meta.len() > MAX_MARKDOWN_BYTES {
        return Err(DomainError::new("UNSUPPORTED_FORMAT", "Tệp Markdown vượt quá giới hạn 64 MB.", false));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
    extract_markdown_str(&raw, display_name)
}

pub fn extract_markdown_str(raw: &str, display_name: &str) -> Result<ExtractedDocument, DomainError> {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);

    let (input, rejected) = bounded_table_input(raw);
    let parser = Parser::new_ext(&input, opts).into_offset_iter();
    let mut remaining = MAX_TABLE_CELLS;
    let mut skipped_table = None;
    let mut warnings = Vec::new();
    let mut blocks = Vec::new();
    let mut order = 0usize;

    let mut cur_kind: Option<BlockKind> = None;
    let mut cur_level: Option<u8> = None;
    let mut cur_ordered = false;
    let mut cur_start: usize = 0;
    let mut cur_buf = String::new();
    let mut cur_list_items: Vec<String> = Vec::new();
    let mut cur_item_buf = String::new();
    let mut in_list_item = false;
    let mut list_depth: usize = 0;

    let mut in_table = false;
    let mut in_table_head = false;
    let mut table_cols: Vec<String> = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_cell = false;
    let mut in_code_block = false;
    let mut code_start: usize = 0;
    let mut code_buf = String::new();

    for (ev, range) in parser {
        if skipped_table.is_some() {
            if matches!(ev, Event::End(TagEnd::Table)) { skipped_table = None; }
            continue;
        }
        if matches!(ev, Event::Text(_) | Event::SoftBreak | Event::HardBreak)
            && rejected.range(..=range.start).next_back().is_some_and(|(_, masked)| {
                range.start < masked.end && range.end <= masked.end
            })
        {
            continue;
        }
        let oversized = match &ev {
            // A masked table can begin in the middle of a paragraph when the preceding text line
            // has no blank separator, so match the overlap instead of the exact start offset.
            Event::Start(Tag::Paragraph) => rejected
                .values()
                .find(|masked| masked.start >= range.start && masked.start < range.end)
                .cloned(),
            Event::Start(Tag::Table(cols)) => {
                let rows = raw[range.clone()].lines().count().saturating_sub(1);
                if let Some(cost) = table_cost(cols.len(), rows, remaining) {
                    remaining -= cost;
                    None
                } else {
                    skipped_table = Some(());
                    Some(range.clone())
                }
            }
            _ => None,
        };
        if let Some(source) = oversized {
            // Inside a list, the text events below already append this prefix to the item.
            let leading = raw[range.start..source.start].trim();
            if !in_list_item && !leading.is_empty() {
                let id = format!("md-b{}", order);
                let norm: String = leading.nfc().collect();
                blocks.push(ExtractedBlock {
                    id: id.clone(), order, kind: BlockKind::Paragraph, level: None, ordered_list: false,
                    raw_text: norm.clone(), normalized_text: norm, list_items: Vec::new(),
                    table_columns: Vec::new(), table_rows: Vec::new(), confidence: 1.0, ocr_derived: false,
                    locator: SourceLocator::TextBlock { block_id: id, start_byte: range.start, end_byte: source.start },
                    unresolved_reason: None,
                });
                order += 1;
            }
            let id = format!("md-b{}", order);
            let reason = "markdown_table_limit";
            warnings.push(format!("{id}: {reason}"));
            blocks.push(ExtractedBlock {
                id: id.clone(), order, kind: BlockKind::Unknown, level: None, ordered_list: false,
                raw_text: raw[source.clone()].into(), normalized_text: String::new(), list_items: Vec::new(),
                table_columns: Vec::new(), table_rows: Vec::new(), confidence: 0.0, ocr_derived: false,
                locator: SourceLocator::TextBlock { block_id: id, start_byte: source.start, end_byte: source.end },
                unresolved_reason: Some(reason.into()),
            });
            order += 1;
            continue;
        }
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                cur_kind = Some(BlockKind::Heading);
                cur_level = Some(level as u8);
                cur_start = range.start;
                cur_buf.clear();
            }
            Event::End(TagEnd::Heading(_)) => {
                let norm: String = cur_buf.trim().nfc().collect();
                if !norm.is_empty() {
                    let id = format!("md-b{}", order);
                    blocks.push(ExtractedBlock {
                        id: id.clone(),
                        order,
                        kind: BlockKind::Heading,
                        level: cur_level,
                        ordered_list: false,
                        raw_text: norm.clone(),
                        normalized_text: norm,
                        list_items: Vec::new(),
                        table_columns: Vec::new(),
                        table_rows: Vec::new(),
                        locator: SourceLocator::TextBlock {
                            block_id: id,
                            start_byte: cur_start,
                            end_byte: range.end.min(raw.len()),
                        },
                        confidence: 1.0,
                        ocr_derived: false,
                        unresolved_reason: None,
                    });
                    order += 1;
                }
                cur_kind = None;
            }
            Event::Start(Tag::Paragraph) if cur_kind.is_none() && !in_list_item && !in_table => {
                cur_kind = Some(BlockKind::Paragraph);
                cur_start = range.start;
                cur_buf.clear();
            }
            Event::End(TagEnd::Paragraph) if cur_kind == Some(BlockKind::Paragraph) => {
                let norm: String = cur_buf.trim().nfc().collect();
                if !norm.is_empty() {
                    let id = format!("md-b{}", order);
                    blocks.push(ExtractedBlock {
                        id: id.clone(),
                        order,
                        kind: BlockKind::Paragraph,
                        level: None,
                        ordered_list: false,
                        raw_text: norm.clone(),
                        normalized_text: norm,
                        list_items: Vec::new(),
                        table_columns: Vec::new(),
                        table_rows: Vec::new(),
                        locator: SourceLocator::TextBlock {
                            block_id: id,
                            start_byte: cur_start,
                            end_byte: range.end.min(raw.len()),
                        },
                        confidence: 1.0,
                        ocr_derived: false,
                        unresolved_reason: None,
                    });
                    order += 1;
                }
                cur_kind = None;
            }
            Event::Start(Tag::List(start_num)) => {
                if list_depth == 0 {
                    cur_kind = Some(BlockKind::List);
                    cur_ordered = start_num.is_some();
                    cur_start = range.start;
                    cur_list_items.clear();
                } else if in_list_item && !cur_item_buf.trim().is_empty() {
                    let norm: String = cur_item_buf.trim().nfc().collect();
                    cur_list_items.push(norm);
                    cur_item_buf.clear();
                }
                list_depth += 1;
            }
            Event::Start(Tag::Item) => {
                in_list_item = true;
                cur_item_buf.clear();
            }
            Event::End(TagEnd::Item) => {
                let norm: String = cur_item_buf.trim().nfc().collect();
                if !norm.is_empty() {
                    cur_list_items.push(norm);
                }
                cur_item_buf.clear();
                if list_depth <= 1 {
                    in_list_item = false;
                }
            }
            Event::End(TagEnd::List(_)) => {
                list_depth = list_depth.saturating_sub(1);
                if list_depth == 0 {
                    in_list_item = false;
                    if !cur_list_items.is_empty() {
                        let joined = cur_list_items.join("\n");
                        let id = format!("md-b{}", order);
                        blocks.push(ExtractedBlock {
                            id: id.clone(),
                            order,
                            kind: BlockKind::List,
                            level: None,
                            ordered_list: cur_ordered,
                            raw_text: joined.clone(),
                            normalized_text: joined,
                            list_items: cur_list_items.clone(),
                            table_columns: Vec::new(),
                            table_rows: Vec::new(),
                            locator: SourceLocator::TextBlock {
                                block_id: id,
                                start_byte: cur_start,
                                end_byte: range.end.min(raw.len()),
                            },
                            confidence: 1.0,
                            ocr_derived: false,
                            unresolved_reason: None,
                        });
                        order += 1;
                    }
                    cur_kind = None;
                }
            }
            Event::Start(Tag::CodeBlock(_)) => {
                if in_list_item && !cur_item_buf.trim().is_empty() {
                    let norm: String = cur_item_buf.trim().nfc().collect();
                    if !norm.is_empty() {
                        cur_list_items.push(norm);
                    }
                    cur_item_buf.clear();
                }
                in_code_block = true;
                code_start = range.start;
                code_buf.clear();
                if !in_list_item && cur_kind.is_none() {
                    cur_kind = Some(BlockKind::Code);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;
                let norm: String = code_buf.trim_end().nfc().collect();
                if !norm.is_empty() {
                    let id = format!("md-b{}", order);
                    blocks.push(ExtractedBlock {
                        id: id.clone(),
                        order,
                        kind: BlockKind::Code,
                        level: None,
                        ordered_list: false,
                        raw_text: norm.clone(),
                        normalized_text: norm,
                        list_items: Vec::new(),
                        table_columns: Vec::new(),
                        table_rows: Vec::new(),
                        locator: SourceLocator::TextBlock {
                            block_id: id,
                            start_byte: code_start,
                            end_byte: range.end.min(raw.len()),
                        },
                        confidence: 1.0,
                        ocr_derived: false,
                        unresolved_reason: None,
                    });
                    order += 1;
                }
                code_buf.clear();
                if !in_list_item && cur_kind == Some(BlockKind::Code) {
                    cur_kind = None;
                }
            }
            Event::Start(Tag::Table(_)) => {
                in_table = true;
                cur_start = range.start;
                table_cols.clear();
                table_rows.clear();
            }
            Event::Start(Tag::TableHead) => {
                in_table_head = true;
                cur_row.clear();
            }
            Event::End(TagEnd::TableHead) => {
                in_table_head = false;
                table_cols = std::mem::take(&mut cur_row);
            }
            Event::Start(Tag::TableRow) => {
                cur_row.clear();
            }
            Event::End(TagEnd::TableRow) => {
                if !cur_row.is_empty() {
                    let mut r = std::mem::take(&mut cur_row);
                    if !table_cols.is_empty() {
                        r.resize(table_cols.len(), String::new());
                    }
                    table_rows.push(r);
                }
            }
            Event::Start(Tag::TableCell) => {
                in_cell = true;
                cur_cell.clear();
            }
            Event::End(TagEnd::TableCell) => {
                in_cell = false;
                cur_row.push(cur_cell.trim().nfc().collect());
            }
            Event::End(TagEnd::Table) => {
                in_table = false;
                if !table_cols.is_empty() && !table_rows.is_empty() {
                    let joined = format!(
                        "{}\n{}",
                        table_cols.join(" | "),
                        table_rows
                            .iter()
                            .map(|r| r.join(" | "))
                            .collect::<Vec<_>>()
                            .join("\n")
                    );
                    let id = format!("md-b{}", order);
                    blocks.push(ExtractedBlock {
                        id: id.clone(),
                        order,
                        kind: BlockKind::Table,
                        level: None,
                        ordered_list: false,
                        raw_text: joined.clone(),
                        normalized_text: joined,
                        list_items: Vec::new(),
                        table_columns: std::mem::take(&mut table_cols),
                        table_rows: std::mem::take(&mut table_rows),
                        locator: SourceLocator::TextBlock {
                            block_id: id,
                            start_byte: cur_start,
                            end_byte: range.end.min(raw.len()),
                        },
                        confidence: 1.0,
                        ocr_derived: false,
                        unresolved_reason: None,
                    });
                    order += 1;
                }
            }
            Event::Text(t) | Event::Code(t) => {
                if in_cell {
                    cur_cell.push_str(&t);
                } else if in_code_block {
                    code_buf.push_str(&t);
                } else if in_list_item {
                    cur_item_buf.push_str(&t);
                } else if cur_kind.is_some() {
                    cur_buf.push_str(&t);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else if in_list_item {
                    cur_item_buf.push(' ');
                } else if cur_kind == Some(BlockKind::Code) {
                    cur_buf.push('\n');
                } else if cur_kind.is_some() {
                    cur_buf.push(' ');
                }
            }
            // HTML events are intentionally ignored (sanitized inert, zero execution)
            Event::Html(_) | Event::InlineHtml(_) => {}
            _ => {}
        }
    }

    let _ = in_table_head;
    Ok(ExtractedDocument {
        format: DocumentFormat::Markdown,
        display_name: display_name.to_string(),
        page_count: None,
        blocks,
        warnings,
    })
}
