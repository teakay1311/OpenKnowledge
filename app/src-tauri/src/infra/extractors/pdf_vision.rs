use crate::domain::types::{DomainError, SourceLocator};
use crate::infra::extractors::{BlockKind, DocumentFormat, ExtractedBlock, ExtractedDocument};
use serde::Deserialize;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_double, c_int, c_uchar, c_uint};
use std::path::Path;
use std::sync::atomic::AtomicI32;
use unicode_normalization::UnicodeNormalization;

#[cfg(target_os = "macos")]
extern "C" {
    fn kb_pdf_extract_json(
        path_utf8: *const c_char,
        password_utf8: *const c_char,
        run_ocr_if_needed: c_int,
        dpi: c_double,
        cancel_flag: *const c_int,
    ) -> *mut c_char;

    fn kb_pdf_page_text(path: *const c_char, password: *const c_char, page: c_uint, status: *mut c_int) -> *mut c_char;

    fn kb_pdf_render_page_png(
        path_utf8: *const c_char,
        password_utf8: *const c_char,
        page_1based: c_uint,
        scale_percent: c_double,
        out_len: *mut usize,
        out_status: *mut c_int,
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
struct NativePdfLine {
    text: String,
    rect: [f64; 4],
}

#[derive(Debug, Deserialize)]
struct NativePdfPage {
    page: u32,
    native_text: String,
    ocr_used: bool,
    #[serde(default)]
    ocr_failed: bool,
    #[serde(default)]
    native_lines: Vec<NativePdfLine>,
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
    extract_pdf_cancellable(path, display_name, password, run_ocr_if_needed, dpi, None)
}

pub fn extract_pdf_cancellable(
    path: &Path,
    display_name: &str,
    password: Option<&str>,
    run_ocr_if_needed: bool,
    dpi: f64,
    cancel_flag: Option<&AtomicI32>,
) -> Result<ExtractedDocument, DomainError> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, display_name, password, run_ocr_if_needed, dpi, cancel_flag);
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
        let cancel_ptr = cancel_flag
            .map(|f| f.as_ptr() as *const c_int)
            .unwrap_or(std::ptr::null());

        let raw_ptr = unsafe {
            kb_pdf_extract_json(
                c_path.as_ptr(),
                c_pw.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                if run_ocr_if_needed { 1 } else { 0 },
                dpi,
                cancel_ptr,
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
            "cancelled" => {
                return Err(DomainError::new("CANCELLED", "Tác vụ nhập PDF đã bị hủy.", false));
            }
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
            let safe_page = page.page.max(1);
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
                        id: format!("pdf-p{}-b{}", safe_page, order),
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
                            page: safe_page,
                            rects: vec![[0.05, 0.08, 0.95, 0.92]],
                            block_id: Some(format!("pdf-p{}-b{}", safe_page, order)),
                        },
                        confidence: 1.0,
                        ocr_derived: false,
                        unresolved_reason: None,
                    });
                    order += 1;
                }
            }

            if page.ocr_used {
                if page.ocr_failed || (page.ocr_blocks.is_empty() && native_trimmed.is_empty()) {
                    warnings.push(format!("Trang {} không nhận diện được chữ (giữ nguồn gốc).", safe_page));
                    blocks.push(ExtractedBlock {
                        id: format!("pdf-p{}-unresolved", safe_page),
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
                            page: safe_page,
                            rects: vec![[0.0, 0.0, 1.0, 1.0]],
                            block_id: Some(format!("pdf-p{}-unresolved", safe_page)),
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
                        if ob.confidence >= 0.75 && page.native_lines.iter().any(|line| {
                            equivalent_ocr_line(&line.text, &norm) && overlaps_half(line.rect, ob.rect)
                        }) {
                            continue;
                        }
                        let unresolved = if ob.confidence < 0.75 {
                            Some(format!("low_ocr_confidence_{:.2}", ob.confidence))
                        } else {
                            None
                        };
                        blocks.push(ExtractedBlock {
                            id: format!("pdf-p{}-ocr-{}", safe_page, order),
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
                                page: safe_page,
                                rects: vec![sanitize_pdf_rect(ob.rect)],
                                block_id: Some(format!("pdf-p{}-ocr-{}", safe_page, order)),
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

/// Read only this page's native text layer. Scanned pages may have no text.
pub fn extract_pdf_page_text(path: &Path, password: Option<&str>, page: u32) -> Result<String, DomainError> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, password, page);
        Err(DomainError::new("RESOURCE_UNAVAILABLE", "PDF page text requires macOS", false))
    }
    #[cfg(target_os = "macos")]
    {
        let path = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| DomainError::invalid_input("path", "NUL byte in path"))?;
        let password = password.map(CString::new).transpose()
            .map_err(|_| DomainError::invalid_input("password", "NUL byte in password"))?;
        let mut status = 3;
        let ptr = unsafe { kb_pdf_page_text(path.as_ptr(), password.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()), page, &mut status) };
        if ptr.is_null() {
            return Err(match status {
                1 => DomainError::new("PDF_PASSWORD_REQUIRED", "PDF requires a password", false),
                2 => DomainError::new("PDF_PASSWORD_INVALID", "Incorrect PDF password", true),
                _ => DomainError::new("SOURCE_RENDER_FAILED", "failed to read PDF page text", true),
            });
        }
        #[derive(Deserialize)]
        struct PageText { text: String }
        let parsed = unsafe { serde_json::from_slice::<PageText>(CStr::from_ptr(ptr).to_bytes()) };
        unsafe { kb_free_c_string(ptr); }
        parsed.map(|page| page.text).map_err(|e| DomainError::new("SOURCE_RENDER_FAILED", e.to_string(), true))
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
        let mut out_status: c_int = 0;
        let ptr = unsafe {
            kb_pdf_render_page_png(
                c_path.as_ptr(),
                c_pw.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                page_1based,
                scale_percent,
                &mut out_len,
                &mut out_status,
            )
        };
        if ptr.is_null() || out_len == 0 {
            let (code, message, retryable) = match out_status {
                1 => ("PDF_PASSWORD_REQUIRED", "PDF requires a password", false),
                2 => ("PDF_PASSWORD_INVALID", "Incorrect PDF password", true),
                _ => ("SOURCE_RENDER_FAILED", "failed to render PDF page", true),
            };
            return Err(DomainError::new(code, message, retryable));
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

fn equivalent_ocr_line(native: &str, ocr: &str) -> bool {
    let native: String = native.nfc().collect();
    native.split_whitespace().eq(ocr.split_whitespace())
}

fn overlaps_half(a: [f64; 4], b: [f64; 4]) -> bool {
    let area = |r: [f64; 4]| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let smaller = area(a).min(area(b));
    let intersection = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    smaller > 0.0 && area(intersection) >= smaller * 0.5
}

fn sanitize_pdf_rect(rect: [f64; 4]) -> [f64; 4] {
    let x0 = if rect[0].is_finite() { rect[0].clamp(0.0, 0.99) } else { 0.0 };
    let y0 = if rect[1].is_finite() { rect[1].clamp(0.0, 0.99) } else { 0.0 };
    let x1 = if rect[2].is_finite() { rect[2].clamp((x0 + 0.01).min(1.0), 1.0) } else { 1.0 };
    let y1 = if rect[3].is_finite() { rect[3].clamp((y0 + 0.01).min(1.0), 1.0) } else { 1.0 };
    [x0, y0, x1, y1]
}

fn infer_pdf_block_kind(text: &str) -> BlockKind {
    let t = text.trim();
    let has_upper_alpha = t.chars().any(|c| c.is_uppercase());
    if t.len() <= 90
        && !t.contains('\n')
        && (t.starts_with("Chương ")
            || t.starts_with("Chapter ")
            || t.starts_with("Bài ")
            || t.starts_with("Phần ")
            || (has_upper_alpha && t.chars().all(|c| !c.is_lowercase())))
    {
        BlockKind::Heading
    } else {
        BlockKind::Paragraph
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::fmt::Write;

    #[test]
    fn ocr_detects_used_image_patterns_but_ignores_unused_resources_and_disabled_ocr() {
        let dir = tempfile::tempdir().unwrap();
        let reused = format!("/Pattern cs /Tile scn {}", "0 0 50 50 re f ".repeat(129));
        for (operator, enabled, expected, image_tile) in [
            ("/Pattern cs /Tile scn 0 0 50 50 re f", true, true, true),
            ("/Pattern CS /Tile SCN 5 w 0 0 m 50 50 l S", true, true, true),
            ("", true, false, true),
            ("/Pattern cs /Tile scn 0 g 0 0 50 50 re f", true, false, true),
            ("q /Pattern cs /Tile scn Q 0 0 50 50 re f", true, false, true),
            ("/Pattern cs /Tile scn q 0 g Q 0 0 50 50 re f", true, true, true),
            ("/DeviceRGB cs 0 0 0 scn", true, false, true),
            ("/Pattern cs /Tile scn 0 0 50 50 re f", false, false, true),
            ("/Pattern cs /Tile scn f", true, false, true),
            ("/Pattern CS /Tile SCN 1 J 12 w 50 50 m S", true, false, true),
            ("/Pattern CS /Tile SCN 1 J 12 w 50 50 m h S", true, true, true),
            ("/Pattern CS /Tile SCN 1 J 12 w 50 50 m s", true, true, true),
            ("/Pattern CS /Tile SCN 1 J 12 w 50 50 m b*", true, true, true),
            ("q 0 0 10 10 re W n /Pattern cs /Tile scn 40 40 40 40 re f Q", true, false, true),
            ("q 0 0 m 20 0 l 20 20 l 0 20 l h W* n /Pattern cs /Tile scn 40 40 40 40 re f Q", true, false, true),
            ("q 0 0 30 30 re W n /Pattern cs /Tile scn 20 20 40 40 re f Q", true, true, true),
            ("q 12 0 4 40 re W n /Pattern CS /Tile SCN 8 w 2 2 8 20 re B Q", true, true, true),
            ("q 18 0 12 60 re W n 2 0 0 2 0 0 cm 1 0 0 1 20 0 cm /Pattern cs /Tile scn 0 0 4 10 re f Q", true, false, true),
            ("q 38 0 20 60 re W n 2 0 0 2 0 0 cm 1 0 0 1 20 0 cm /Pattern cs /Tile scn 0 0 4 10 re f Q", true, true, true),
            ("25 0 10 30 re W n q 0 0 5 5 re W n 2 0 0 2 0 0 cm Q /Pattern cs /Tile scn 26 2 4 10 re f", true, true, true),
            (reused.as_str(), true, false, false),
        ] {
            let path = dir.path().join("pattern.pdf");
            let stream = |dict: &str, data: &str| {
                format!("<< {dict} /Length {} >>\nstream\n{data}\nendstream", data.len())
            };
            let objects = [
                "<< /Type /Catalog /Pages 2 0 R >>".into(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 120 120] /Contents 5 0 R
                    /Resources << /Font << /F 4 0 R >> /Pattern << /Tile 6 0 R >> >> >>".into(),
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
                stream("", &format!("BT /F 12 Tf 5 90 Td (Note) Tj ET\n{operator}")),
                stream(
                    "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1
                        /BBox [0 0 50 50] /XStep 50 /YStep 50 /Resources << /XObject << /Image 7 0 R >> >>",
                    if image_tile { "q 50 0 0 50 0 0 cm /Image Do Q" } else { "0 g 0 0 25 25 re f" },
                ),
                stream("/Type /XObject /Subtype /Image /Width 1 /Height 1
                    /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /ASCIIHexDecode", "ff0000>"),
            ];
            let mut pdf = String::from("%PDF-1.4\n");
            let mut offsets = Vec::new();
            for (index, obj) in objects.iter().enumerate() {
                offsets.push(pdf.len());
                writeln!(pdf, "{} 0 obj\n{obj}\nendobj", index + 1).unwrap();
            }
            let xref = pdf.len();
            writeln!(pdf, "xref\n0 {}\n0000000000 65535 f ", objects.len() + 1).unwrap();
            for offset in offsets {
                writeln!(pdf, "{offset:010} 00000 n ").unwrap();
            }
            writeln!(pdf, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF", objects.len() + 1).unwrap();
            std::fs::write(&path, pdf).unwrap();

            let c_path = CString::new(path.to_str().unwrap()).unwrap();
            let ptr = unsafe { kb_pdf_extract_json(c_path.as_ptr(), std::ptr::null(), i32::from(enabled), 72.0, std::ptr::null()) };
            assert!(!ptr.is_null());
            let response = unsafe { CStr::from_ptr(ptr).to_bytes().to_vec() };
            unsafe { kb_free_c_string(ptr) };
            let response: NativePdfExtractResponse = serde_json::from_slice(&response).unwrap();
            assert_eq!(response.status, "ok");
            assert_eq!(response.pages[0].native_text.trim(), "Note");
            // Recognition availability varies on CI. This test verifies the native OCR decision.
            assert_eq!(response.pages[0].ocr_used, expected, "{operator}, OCR enabled = {enabled}");
        }
    }
}
