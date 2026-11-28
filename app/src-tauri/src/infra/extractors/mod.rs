pub mod docx;
pub mod json_pkg;
pub mod markdown;
pub mod pdf_vision;
pub mod text;

use crate::domain::types::{DomainError, SourceLocator};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DocumentFormat {
    Pdf,
    Docx,
    Markdown,
    Text,
    Json,
}

impl DocumentFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Markdown => "markdown",
            Self::Text => "text",
            Self::Json => "json",
        }
    }

    pub fn detect(path: &Path, header_bytes: &[u8]) -> Result<Self, DomainError> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => {
                if header_bytes.starts_with(b"%PDF-") {
                    Ok(Self::Pdf)
                } else {
                    Err(DomainError::new(
                        "UNSUPPORTED_FORMAT",
                        "PDF file missing %PDF- magic header",
                        false,
                    ))
                }
            }
            "docx" => {
                if header_bytes.starts_with(b"PK\x03\x04") {
                    Ok(Self::Docx)
                } else {
                    Err(DomainError::new(
                        "UNSUPPORTED_FORMAT",
                        "DOCX file missing ZIP magic header",
                        false,
                    ))
                }
            }
            "md" | "markdown" => Ok(Self::Markdown),
            "txt" => Ok(Self::Text),
            "json" => Ok(Self::Json),
            _ => Err(DomainError::new(
                "UNSUPPORTED_FORMAT",
                format!("unsupported extension .{ext}; allowed: pdf, docx, md, txt, json"),
                false,
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Heading,
    Paragraph,
    List,
    Table,
    Code,
    Quote,
    Image,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedBlock {
    pub id: String,
    pub order: usize,
    pub kind: BlockKind,
    pub level: Option<u8>, // heading level 1..6 or list ordered/unordered
    pub ordered_list: bool,
    pub raw_text: String,
    pub normalized_text: String,
    pub list_items: Vec<String>,
    pub table_columns: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub locator: SourceLocator,
    pub confidence: f32,
    pub ocr_derived: bool,
    pub unresolved_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedDocument {
    pub format: DocumentFormat,
    pub display_name: String,
    pub page_count: Option<u32>,
    pub blocks: Vec<ExtractedBlock>,
    pub warnings: Vec<String>,
}

pub fn extract_file(
    path: &Path,
    display_name: &str,
    format: DocumentFormat,
    pdf_password: Option<&str>,
) -> Result<ExtractedDocument, DomainError> {
    extract_file_cancellable(path, display_name, format, pdf_password, None)
}

pub fn extract_file_cancellable(
    path: &Path,
    display_name: &str,
    format: DocumentFormat,
    pdf_password: Option<&str>,
    cancel_flag: Option<&std::sync::atomic::AtomicI32>,
) -> Result<ExtractedDocument, DomainError> {
    match format {
        DocumentFormat::Pdf => pdf_vision::extract_pdf_cancellable(path, display_name, pdf_password, true, 200.0, cancel_flag),
        DocumentFormat::Docx => docx::extract_docx(path, display_name),
        DocumentFormat::Markdown => markdown::extract_markdown(path, display_name),
        DocumentFormat::Text => text::extract_text(path, display_name),
        DocumentFormat::Json => {
            // JSON packages use the dedicated strict KnowledgePackageV1 codec
            let _ = json_pkg::parse_knowledge_package_file(path)?;
            Ok(ExtractedDocument {
                format: DocumentFormat::Json,
                display_name: display_name.to_string(),
                page_count: None,
                blocks: Vec::new(),
                warnings: Vec::new(),
            })
        }
    }
}
