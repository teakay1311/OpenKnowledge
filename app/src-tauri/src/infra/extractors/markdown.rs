use crate::domain::types::{DomainError, SourceLocator};
use crate::infra::extractors::{BlockKind, DocumentFormat, ExtractedBlock, ExtractedDocument};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::fs;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// Markdown AST extractor via `pulldown-cmark` (Spec B §3, IV3-15):
/// Preserves headings, lists, tables, fenced code blocks as inert text, quotes, and UTF-8 byte ranges.
/// Never fetches external images/links; raw HTML is ignored/inert.
const MAX_MARKDOWN_BYTES: u64 = 64 * 1024 * 1024;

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

    let parser = Parser::new_ext(raw, opts).into_offset_iter();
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
                table_cols = cur_row.clone();
                cur_row.clear();
            }
            Event::Start(Tag::TableRow) => {
                cur_row.clear();
            }
            Event::End(TagEnd::TableRow) => {
                if !cur_row.is_empty() {
                    let mut r = cur_row.clone();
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
                        table_columns: table_cols.clone(),
                        table_rows: table_rows.clone(),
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
        warnings: Vec::new(),
    })
}
