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

// GFM parsing pads sparse rows before yielding events. Use the ranges from
// parsing with tables disabled, including inline content directly in tight items.
fn table_candidate_ranges(raw: &str) -> Vec<(Range<usize>, bool, bool)> {
    let mut ranges = Vec::new();
    let mut stack = Vec::new();
    let mut direct_item_text: Option<Range<usize>> = None;
    for (event, range) in Parser::new(raw).into_offset_iter() {
        let inline = matches!(&event,
            Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
            | Event::Text(_) | Event::Code(_) | Event::InlineHtml(_) | Event::SoftBreak | Event::HardBreak
        );
        if stack.last() == Some(&TagEnd::Item) {
            if inline {
                let span = direct_item_text.get_or_insert(range.clone());
                span.end = range.end;
            } else if let Some(mut span) = direct_item_text.take() {
                if raw.as_bytes().get(span.end) == Some(&b'\r') { span.end += 1; }
                if raw.as_bytes().get(span.end) == Some(&b'\n') { span.end += 1; }
                ranges.push((span, true, stack.iter().any(|tag| matches!(tag, TagEnd::BlockQuote(_)))));
            }
        }
        match event {
            Event::Start(tag) => {
                if matches!(tag, Tag::Paragraph | Tag::Heading { .. }) {
                    let quoted = stack.iter().any(|tag| matches!(tag, TagEnd::BlockQuote(_)));
                    ranges.push((range, quoted || stack.contains(&TagEnd::Item), quoted));
                }
                stack.push(tag.to_end());
            }
            Event::End(_) => { stack.pop(); }
            _ => {}
        }
    }
    ranges.sort_by_key(|(range, _, _)| range.start);
    ranges
}

fn bounded_table_input(raw: &str, mut remaining: usize) -> (Cow<'_, str>, BTreeMap<usize, Range<usize>>) {
    let mut rejected = BTreeMap::new();
    if !raw.contains('|') { return (Cow::Borrowed(raw), rejected); }
    for (range, nested, quoted) in table_candidate_ranges(raw) {
        let mut lines = raw[range.clone()].split_inclusive('\n');
        let mut start = range.start;
        let Some(mut head) = lines.next() else { continue; };
        while let Some(line) = lines.next() {
            let trim_prefix = |c: char| c.is_ascii_whitespace() || (quoted && c == '>');
            let delimiter = line.trim_start_matches(trim_prefix).trim_end();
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
                    // The table probe has no surrounding quote or list, so
                    // normalize its container indentation without changing source offsets.
                    let probe = if nested {
                        Cow::Owned(format!("{}\n{}\n", head.trim_start_matches(trim_prefix).trim_end(), delimiter))
                    } else {
                        Cow::Borrowed(header)
                    };
                    if Parser::new_ext(&probe, Options::ENABLE_TABLES).any(|e| matches!(e, Event::Start(Tag::Table(_)))) {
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
    let raw = read_markdown(path)?;
    extract_markdown_str(&raw, display_name)
}

pub(crate) fn read_markdown(path: &Path) -> Result<String, DomainError> {
    let meta = fs::metadata(path)
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
    if meta.len() > MAX_MARKDOWN_BYTES {
        return Err(DomainError::new("UNSUPPORTED_FORMAT", "Tệp Markdown vượt quá giới hạn 64 MB.", false));
    }
    fs::read_to_string(path).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))
}

pub fn extract_markdown_str(raw: &str, display_name: &str) -> Result<ExtractedDocument, DomainError> {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);

    let (input, rejected) = bounded_table_input(raw, MAX_TABLE_CELLS);
    let parser = Parser::new_ext(&input, opts).into_offset_iter();
    let mut remaining = MAX_TABLE_CELLS;
    let mut skipped_table = None;
    let mut reported_tables = std::collections::BTreeSet::new();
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
        let masked_text = matches!(ev, Event::Text(_) | Event::SoftBreak | Event::HardBreak)
            .then(|| rejected.range(..=range.start).next_back())
            .flatten()
            .map(|(_, masked)| masked)
            .filter(|masked| range.start < masked.end && range.end <= masked.end);
        let oversized = match &ev {
            Event::Start(Tag::Paragraph) => rejected.range(range.start..range.end)
                .next().map(|(_, masked)| masked.clone()),
            _ if masked_text.is_some() => masked_text.cloned(),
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
            if !reported_tables.insert(source.start) { continue; }
            // Inside a list, the text events below already append this prefix to the item.
            let leading = raw.get(range.start..source.start).unwrap_or("").trim();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_tables_use_the_same_cell_budget_and_keep_source_offsets() {
        for (first, next) in [("> ", "> "), ("1000. ", "      ")] {
            let doc = format!("Tiếng Việt\n\n{first}| A | B |\n{next}| - | - |\n{next}| a | b |\n\nKết.\n");
            let (normal, no_warnings) = bounded_table_input(&doc, 4);
            assert_eq!(normal, doc);
            assert!(no_warnings.is_empty());
            assert!(extract_markdown_str(&doc, "nested.md").unwrap().blocks.iter()
                .any(|block| block.kind == BlockKind::Table));
            let (masked, rejected) = bounded_table_input(&doc, 3);
            let start = doc.find("| A").unwrap();
            assert_eq!(rejected.len(), 1);
            let range = rejected.get(&start).unwrap();
            assert!(doc.is_char_boundary(range.start) && doc.is_char_boundary(range.end));
            assert_eq!(masked.len(), doc.len());
            assert!(masked.starts_with("Tiếng Việt") && masked.ends_with("Kết.\n"));
        }
    }

    #[test]
    fn masks_oversized_tight_list_table_before_gfm_parsing() {
        let header = format!("|{}", "h|".repeat(MAX_TABLE_COLUMNS + 1));
        let delimiter = format!("|{}", "-|".repeat(MAX_TABLE_COLUMNS + 1));
        let raw = format!("- Before\n- {header}\n  {delimiter}\n  |v|\n- After\n");
        let (masked, regions) = bounded_table_input(&raw, MAX_TABLE_CELLS);
        let start = raw.find(&header).unwrap();
        let end = raw.find("- After").unwrap();
        assert_eq!(regions.values().cloned().collect::<Vec<_>>(), [start..end]);
        assert_eq!(masked.len(), raw.len());
        assert!(!Parser::new_ext(&masked, Options::ENABLE_TABLES)
            .any(|event| matches!(event, Event::Start(Tag::Table(_)))));
        let doc = extract_markdown_str(&raw, "tight.md").unwrap();
        let unresolved = doc.blocks.iter().filter(|block| block.unresolved_reason.is_some()).count();
        assert_eq!(unresolved, 1);
        assert_eq!(doc.blocks.iter().flat_map(|block| &block.list_items)
            .map(String::as_str).collect::<Vec<_>>(), ["Before", "After"]);
    }
}
