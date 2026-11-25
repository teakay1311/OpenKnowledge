use crate::domain::types::{DomainError, SourceLocator};
use crate::infra::extractors::{BlockKind, DocumentFormat, ExtractedBlock, ExtractedDocument};
use serde::Deserialize;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_double, c_int, c_uchar, c_uint};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

#[cfg(target_os = "macos")]
extern "C" {
    fn kb_pdf_extract_json(
        path_utf8: *const c_char,
        password_utf8: *const c_char,
        run_ocr_if_needed: c_int,
        dpi: c_double,
    ) -> *mut c_char;

    fn kb_pdf_render_page_png(
        path_utf8: *const c_char,
        password_utf8: *const c_char,
        page_1based: c_uint,
        scale_percent: c_double,
        out_len: *mut usize,
    ) -> *mut c_uchar;

    fn kb_free_c_string(ptr: *mut c_char);
    fn kb_free_bytes(ptr: *mut c_uchar);
}

#[derive(Debug, Deserialize)]
struct NativeOcrBlock {
    text: String,
    confidence: f32,
    rect: [f64; 4],
}

#[derive(Debug, Deserialize)]
struct NativePdfPage {
    page: u32,
    native_text: String,
    ocr_used: bool,
    ocr_blocks: Vec<NativeOcrBlock>,
}

#[derive(Debug, Deserialize)]
struct NativePdfExtractResponse {
    status: String,
    #[serde(default)]
    page_count: u32,
    #[serde(default)]
    pages: Vec<NativePdfPage>,
    #[serde(default)]
    error: Option<String>,
}

/// Extract PDF pages via macOS native PDFKit + Apple Vision local OCR (vi-VN + en-US).
/// Password is passed ephemerally over C ABI in RAM and never written to disk or logged.
pub fn extract_pdf(
    path: &Path,
    display_name: &str,
    password: Option<&str>,
    run_ocr_if_needed: bool,
    dpi: f64,
) -> Result<ExtractedDocument, DomainError> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, display_name, password, run_ocr_if_needed, dpi);
        return Err(DomainError::new(
            "RESOURCE_UNAVAILABLE",
            "PDFKit/Vision bridge is macOS-only",
            false,
        ));
    }

    #[cfg(target_os = "macos")]
    {
        let c_path = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| DomainError::invalid_input("path", "NUL byte in path"))?;
        let c_pw = match password {
            Some(p) if !p.is_empty() => Some(
                CString::new(p.as_bytes())
                    .map_err(|_| DomainError::invalid_input("password", "NUL byte in password"))?,
            ),
            _ => None,
        };

        let raw_ptr = unsafe {
            kb_pdf_extract_json(
                c_path.as_ptr(),
                c_pw.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                if run_ocr_if_needed { 1 } else { 0 },
                dpi,
            )
        };
        if raw_ptr.is_null() {
            return Err(DomainError::new("READ_FAILED", "native PDF extractor returned null", true));
        }
        let json_str = unsafe {
            let s = CStr::from_ptr(raw_ptr).to_string_lossy().into_owned();
            kb_free_c_string(raw_ptr);
            s
        };

        let resp: NativePdfExtractResponse = serde_json::from_str(&json_str).map_err(|e| {
            DomainError::new("READ_FAILED", format!("native PDF response decode failed: {e}"), false)
        })?;

        match resp.status.as_str() {
            "password_required" => {
                return Err(DomainError::new(
                    "PDF_PASSWORD_REQUIRED",
                    "PDF is encrypted and requires a password",
                    false,
                ));
            }
            "password_invalid" => {
                return Err(DomainError::new(
                    "PDF_PASSWORD_INVALID",
                    "Incorrect PDF password",
                    true,
                ));
            }
            "ok" => {}
            _ => {
                return Err(DomainError::new(
                    "UNSUPPORTED_FORMAT",
                    resp.error.unwrap_or_else(|| "PDF extraction failed".into()),
                    false,
                ));
            }
        }

        let mut blocks = Vec::new();
        let mut warnings = Vec::new();
        let mut order = 0usize;

        for page in resp.pages {
            let native_norm: String = page.native_text.nfc().collect();
            let native_trimmed = native_norm.trim();

            if !native_trimmed.is_empty() {
                for para in native_trimmed.split("\n\n") {
                    let p = para.trim();
                    if p.is_empty() {
                        continue;
                    }
                    let kind = infer_pdf_block_kind(p);
                    blocks.push(ExtractedBlock {
                        id: format!("pdf-p{}-b{}", page.page, order),
                        order,
                        kind,
                        level: if kind == BlockKind::Heading { Some(2) } else { None },
                        ordered_list: false,
                        raw_text: p.to_string(),
                        normalized_text: p.nfc().collect(),
                        list_items: Vec::new(),
                        table_columns: Vec::new(),
                        table_rows: Vec::new(),
                        locator: SourceLocator::PdfPage {
                            page: page.page,
                            rects: vec![[0.05, 0.08, 0.95, 0.92]],
                            block_id: Some(format!("pdf-p{}-b{}", page.page, order)),
                        },
                        confidence: 1.0,
                        ocr_derived: false,
                        unresolved_reason: None,
                    });
                    order += 1;
                }
            }

            if page.ocr_used {
                if page.ocr_blocks.is_empty() && native_trimmed.is_empty() {
                    warnings.push(format!("Trang {} không nhận diện được chữ (giữ nguồn gốc).", page.page));
                    blocks.push(ExtractedBlock {
                        id: format!("pdf-p{}-unresolved", page.page),
                        order,
                        kind: BlockKind::Unknown,
                        level: None,
                        ordered_list: false,
                        raw_text: String::new(),
                        normalized_text: String::new(),
                        list_items: Vec::new(),
                        table_columns: Vec::new(),
                        table_rows: Vec::new(),
                        locator: SourceLocator::PdfPage {
                            page: page.page,
                            rects: vec![[0.0, 0.0, 1.0, 1.0]],
                            block_id: Some(format!("pdf-p{}-unresolved", page.page)),
                        },
                        confidence: 0.0,
                        ocr_derived: true,
                        unresolved_reason: Some("unreadable_scan_page".into()),
                    });
                    order += 1;
                } else {
                    for ob in page.ocr_blocks {
                        let norm: String = ob.text.nfc().collect();
                        // Never deduplicate if native text differs in numbers/symbols (Spec B §7.3, IV3-14)
                        if !native_trimmed.is_empty()
                            && native_trimmed.contains(norm.trim())
                            && ob.confidence >= 0.75
                        {
                            continue;
                        }
                        let unresolved = if ob.confidence < 0.75 {
                            Some(format!("low_ocr_confidence_{:.2}", ob.confidence))
                        } else {
                            None
                        };
                        blocks.push(ExtractedBlock {
                            id: format!("pdf-p{}-ocr-{}", page.page, order),
                            order,
                            kind: infer_pdf_block_kind(&norm),
                            level: None,
                            ordered_list: false,
                            raw_text: ob.text,
                            normalized_text: norm,
                            list_items: Vec::new(),
                            table_columns: Vec::new(),
                            table_rows: Vec::new(),
                            locator: SourceLocator::PdfPage {
                                page: page.page,
                                rects: vec![ob.rect],
                                block_id: Some(format!("pdf-p{}-ocr-{}", page.page, order)),
                            },
                            confidence: ob.confidence,
                            ocr_derived: true,
                            unresolved_reason: unresolved,
                        });
                        order += 1;
                    }
                }
            }
        }

        Ok(ExtractedDocument {
            format: DocumentFormat::Pdf,
            display_name: display_name.to_string(),
            page_count: Some(resp.page_count),
            blocks,
            warnings,
        })
    }
}

/// Render a 1-based PDF page as PNG bytes for `UI-009 Source Viewer`.
pub fn render_pdf_page_png(
    path: &Path,
    password: Option<&str>,
    page_1based: u32,
    scale_percent: f64,
) -> Result<Vec<u8>, DomainError> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, password, page_1based, scale_percent);
        return Err(DomainError::new(
            "RESOURCE_UNAVAILABLE",
            "PDF page rendering requires macOS",
            false,
        ));
    }

    #[cfg(target_os = "macos")]
    {
        let c_path = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| DomainError::invalid_input("path", "NUL byte in path"))?;
        let c_pw = match password {
            Some(p) if !p.is_empty() => Some(
                CString::new(p.as_bytes())
                    .map_err(|_| DomainError::invalid_input("password", "NUL byte in password"))?,
            ),
            _ => None,
        };
        let mut out_len: usize = 0;
        let ptr = unsafe {
            kb_pdf_render_page_png(
                c_path.as_ptr(),
                c_pw.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                page_1based,
                scale_percent,
                &mut out_len,
            )
        };
        if ptr.is_null() || out_len == 0 {
            return Err(DomainError::new(
                "SOURCE_NOT_FOUND",
                "failed to render PDF page",
                true,
            ));
        }
        let bytes = unsafe {
            let slice = std::slice::from_raw_parts(ptr, out_len);
            let vec = slice.to_vec();
            kb_free_bytes(ptr);
            vec
        };
        Ok(bytes)
    }
}

fn infer_pdf_block_kind(text: &str) -> BlockKind {
    let t = text.trim();
    if t.len() <= 90
        && !t.contains('\n')
        && (t.starts_with("Chương ")
            || t.starts_with("Chapter ")
            || t.starts_with("Bài ")
            || t.starts_with("Phần ")
            || t.chars().all(|c| !c.is_lowercase()))
    {
        BlockKind::Heading
    } else {
        BlockKind::Paragraph
    }
}
