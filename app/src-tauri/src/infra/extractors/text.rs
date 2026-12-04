use crate::domain::types::{DomainError, SourceLocator};
use crate::infra::extractors::{BlockKind, DocumentFormat, ExtractedBlock, ExtractedDocument};
use std::fs;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// Strict TXT extractor supporting UTF-8 (with/without BOM) and UTF-16 LE/BE BOM.
/// Rejects invalid encodings cleanly rather than producing mojibake (Spec B §3, IV3-15).
const MAX_TEXT_BYTES: u64 = 64 * 1024 * 1024;

fn read_txt_bytes(path: &Path) -> Result<Vec<u8>, DomainError> {
    let meta = fs::metadata(path)
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
    if meta.len() > MAX_TEXT_BYTES {
        return Err(DomainError::new("UNSUPPORTED_FORMAT", "Tệp văn bản vượt quá giới hạn 64 MB.", false));
    }
    fs::read(path).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))
}

pub fn extract_text(path: &Path, display_name: &str) -> Result<ExtractedDocument, DomainError> {
    extract_text_bytes(&read_txt_bytes(path)?, display_name)
}

pub fn read_text_for_view(path: &Path) -> Result<String, DomainError> {
    decode_text(&read_txt_bytes(path)?)
}

fn decode_text(bytes: &[u8]) -> Result<String, DomainError> {
    if bytes.is_empty() {
        return Err(DomainError::new(
            "UNSUPPORTED_FORMAT",
            "TXT file is empty",
            false,
        ));
    }

    let decoded = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        std::str::from_utf8(&bytes[3..])
            .map(|s| s.to_string())
            .map_err(|_| DomainError::new("UNSUPPORTED_FORMAT", "invalid UTF-8 BOM text", false))?
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        decode_utf16(&bytes[2..], false)?
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        decode_utf16(&bytes[2..], true)?
    } else {
        std::str::from_utf8(bytes)
            .map(|s| s.to_string())
            .map_err(|_| {
                DomainError::new(
                    "UNSUPPORTED_FORMAT",
                    "unsupported text encoding; only valid UTF-8 and UTF-16 BOM are accepted",
                    false,
                )
            })?
    };

    Ok(decoded.replace("\r\n", "\n"))
}

pub fn extract_text_bytes(bytes: &[u8], display_name: &str) -> Result<ExtractedDocument, DomainError> {
    let decoded = decode_text(bytes)?;
    Ok(extract_decoded_text(&decoded, display_name))
}

pub(crate) fn extract_decoded_text(normalized_full: &str, display_name: &str) -> ExtractedDocument {
    let mut blocks = Vec::new();
    let mut order = 0usize;
    let mut cursor = 0usize;

    for raw_para in normalized_full.split("\n\n") {
        let start = cursor;
        let end = start + raw_para.len();
        cursor = (end + 2).min(normalized_full.len());

        let trimmed = raw_para.trim();
        if trimmed.is_empty() {
            continue;
        }
        let norm: String = trimmed.nfc().collect();
        let id = format!("txt-b{}", order);
        let is_heading = norm.len() <= 80
            && !norm.contains('\n')
            && !norm.ends_with('.')
            && !norm.contains(" là ")
            && !norm.contains(" is ")
            && !norm.contains(": ")
            && norm.chars().any(|c| c.is_alphabetic());
        blocks.push(ExtractedBlock {
            id: id.clone(),
            order,
            kind: if is_heading {
                BlockKind::Heading
            } else {
                BlockKind::Paragraph
            },
            level: if is_heading { Some(2) } else { None },
            ordered_list: false,
            raw_text: trimmed.to_string(),
            normalized_text: norm,
            list_items: Vec::new(),
            table_columns: Vec::new(),
            table_rows: Vec::new(),
            locator: SourceLocator::TextBlock {
                block_id: id,
                start_byte: start,
                end_byte: end.min(normalized_full.len()),
            },
            confidence: 1.0,
            ocr_derived: false,
            unresolved_reason: None,
        });
        order += 1;
    }

    ExtractedDocument {
        format: DocumentFormat::Text,
        display_name: display_name.to_string(),
        page_count: None,
        blocks,
        warnings: Vec::new(),
    }
}

fn decode_utf16(bytes: &[u8], big_endian: bool) -> Result<String, DomainError> {
    if bytes.len() % 2 != 0 {
        return Err(DomainError::new(
            "UNSUPPORTED_FORMAT",
            "truncated UTF-16 byte stream",
            false,
        ));
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| {
            if big_endian {
                u16::from_be_bytes([c[0], c[1]])
            } else {
                u16::from_le_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16(&units)
        .map_err(|_| DomainError::new("UNSUPPORTED_FORMAT", "invalid UTF-16 surrogate pair", false))
}
