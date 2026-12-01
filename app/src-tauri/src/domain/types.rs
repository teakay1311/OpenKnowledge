use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Id = String;

/// System folder ID protected from rename/delete (Spec D §6, §15)
pub const SYSTEM_UNCLASSIFIED_FOLDER_ID: &str = "folder-unclassified";
pub const SYSTEM_UNCLASSIFIED_FOLDER_NAME: &str = "Chưa phân loại";
pub const CURRENT_SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadEnvelope<T> {
    pub request_id: Id,
    pub database_generation_id: Id,
    pub payload: T,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteEnvelope<T> {
    pub request_id: Id,
    pub database_generation_id: Id,
    #[serde(default)]
    pub expected_revision: Option<BTreeMap<Id, Value>>,
    #[serde(default)]
    pub expected_session_version: Option<i64>,
    #[serde(default)]
    pub lease_id: Option<Id>,
    pub payload: T,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IpcResult<T> {
    Ok {
        request_id: Id,
        database_generation_id: Id,
        data_revision: i64,
        sequence: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        previous_generation: Option<Id>,
        data: T,
    },
    Cancelled {
        request_id: Id,
        database_generation_id: Id,
    },
    Error {
        request_id: Id,
        database_generation_id: Id,
        error: DomainError,
    },
}

impl<T> IpcResult<T> {
    pub fn ok(
        request_id: Id,
        database_generation_id: Id,
        data_revision: i64,
        sequence: i64,
        data: T,
    ) -> Self {
        Self::Ok {
            request_id,
            database_generation_id,
            data_revision,
            sequence,
            previous_generation: None,
            data,
        }
    }

    pub fn cancelled(request_id: Id, database_generation_id: Id) -> Self {
        Self::Cancelled {
            request_id,
            database_generation_id,
        }
    }

    pub fn err(request_id: Id, database_generation_id: Id, error: DomainError) -> Self {
        Self::Error {
            request_id,
            database_generation_id,
            error,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DomainError {
    pub code: String,
    pub message_key: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub affected_ids: Option<Vec<Id>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<BTreeMap<String, Value>>,
}

impl DomainError {
    pub fn new(code: impl Into<String>, message_key: impl Into<String>, retryable: bool) -> Self {
        Self {
            code: code.into(),
            message_key: message_key.into(),
            retryable,
            field: None,
            affected_ids: None,
            current_revision: None,
            details: None,
        }
    }

    pub fn with_field(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }

    pub fn with_affected(mut self, ids: Vec<Id>) -> Self {
        self.affected_ids = Some(ids);
        self
    }

    pub fn with_revision(mut self, rev: i64) -> Self {
        self.current_revision = Some(rev);
        self
    }

    pub fn with_detail(mut self, key: impl Into<String>, val: Value) -> Self {
        self.details
            .get_or_insert_with(BTreeMap::new)
            .insert(key.into(), val);
        self
    }

    pub fn invalid_input(field: &str, msg: &str) -> Self {
        Self::new("INVALID_INPUT", msg, false).with_field(field)
    }

    pub fn not_found(code: &str, msg: &str) -> Self {
        Self::new(code, msg, false)
    }

    pub fn conflict(code: &str, msg: &str, current_revision: Option<i64>) -> Self {
        let mut e = Self::new(code, msg, true);
        e.current_revision = current_revision;
        e
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EventEnvelope<T = Value> {
    pub event_id: Id,
    pub event_type: String,
    pub database_generation_id: Id,
    pub data_revision: i64,
    pub sequence: i64,
    pub payload: T,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AppLifecycleState {
    Booting,
    Recovering,
    Migrating,
    Ready,
    Quiescing,
    Maintenance,
    RecoveryRequired,
    ShuttingDown,
    Stopped,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TopicKind {
    Structured,
    StandalonePractice,
}

impl TopicKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Structured => "structured",
            Self::StandalonePractice => "standalone_practice",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "structured" => Some(Self::Structured),
            "standalone_practice" => Some(Self::StandalonePractice),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Chapter,
    Lesson,
    Summary,
    Slide,
    Ku,
    Flashcard,
    Question,
    GameContent,
}

impl EntityKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Chapter => "chapter",
            Self::Lesson => "lesson",
            Self::Summary => "summary",
            Self::Slide => "slide",
            Self::Ku => "ku",
            Self::Flashcard => "flashcard",
            Self::Question => "question",
            Self::GameContent => "game_content",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NodeOrigin {
    Source,
    User,
    Imported,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NodeStatus {
    Valid,
    Quarantined,
    Invalid,
    Suspended,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CoverageStatus {
    Represented,
    SourceReading,
    Duplicate,
    NonLearning,
    Unresolved,
    Pending,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RevisionClass {
    Metadata,
    Cosmetic,
    Semantic,
    Structural,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceLocator {
    PdfPage {
        page: u32, // 1-based
        rects: Vec<[f64; 4]>, // normalized [x0, y0, x1, y1] in 0.0..=1.0
        #[serde(skip_serializing_if = "Option::is_none")]
        block_id: Option<String>,
    },
    TextBlock {
        block_id: String,
        start_byte: usize,
        end_byte: usize,
    },
    JsonPointer {
        pointer: String, // RFC 6901
    },
}

pub(crate) fn read_pdf_locator_exact(json: &str) -> Option<SourceLocator> {
    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Kind {
        PdfPage,
    }
    #[derive(Deserialize)]
    struct StoredLocator {
        #[serde(rename = "kind")]
        _kind: Kind,
        page: u32,
        rects: Vec<[Box<serde_json::value::RawValue>; 4]>,
        block_id: Option<String>,
    }
    let StoredLocator { page, rects, block_id, .. } = serde_json::from_str(json).ok()?;
    if page == 0 || rects.is_empty() {
        return None;
    }
    let rects = rects.into_iter().map(|rect| {
        // Match the stored number exactly without serde_json's default f64 rounding.
        let [x0, y0, x1, y1] = rect.map(|value| value.get().parse::<f64>().ok());
        let (x0, y0, x1, y1) = (x0?, y0?, x1?, y1?);
        (0.0 <= x0 && x0 < x1 && x1 <= 1.0 && 0.0 <= y0 && y0 < y1 && y1 <= 1.0)
            .then_some([x0, y0, x1, y1])
    }).collect::<Option<Vec<_>>>()?;
    Some(SourceLocator::PdfPage { page, rects, block_id })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SourceRef {
    pub source_version_id: Id,
    pub locator: SourceLocator,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    pub availability: String, // "available" | "missing"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

// =========================================================================
// 19 Fixed Templates — Canonical Discriminated Payloads (Spec H §3)
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SlideListItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ComparisonCriterion {
    pub id: String,
    pub label: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OrderedStep {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_refs: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SummaryKeyPoint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub text: String,
    #[serde(default)]
    pub dependency_refs: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ClozeBlankAnswer {
    pub id: String,
    pub answer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QaOption {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QaClozeBlank {
    pub id: String,
    pub accepted_answers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ClozeNormalization {
    #[serde(default = "default_true")]
    pub trim: bool,
    #[serde(default = "default_true")]
    pub collapse_whitespace: bool,
    #[serde(default = "default_true")]
    pub case_insensitive: bool,
    /// Must remain true — Vietnamese diacritics are never folded for grading (Spec E §11.1)
    #[serde(default = "default_true")]
    pub preserve_accents: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ClozeNormalization {
    fn default() -> Self {
        Self {
            trim: true,
            collapse_whitespace: true,
            case_insensitive: true,
            preserve_accents: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MatchingPair {
    pub id: String,
    pub left: String,
    pub right: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_refs: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WordBankToken {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TokenReusePolicy {
    SingleUse,
    Reusable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "template_id")]
pub enum TemplatePayload {
    #[serde(rename = "S-T01")]
    ST01 {
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        intro: Option<String>,
        objectives: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scope: Option<String>,
    },
    #[serde(rename = "S-T02")]
    ST02 {
        title: String,
        definition: String,
        explanation: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        example: Option<String>,
    },
    #[serde(rename = "S-T03")]
    ST03 {
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        intro: Option<String>,
        items: Vec<SlideListItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        example: Option<String>,
    },
    #[serde(rename = "S-T04")]
    ST04 {
        title: String,
        labels: Vec<String>,
        criteria: Vec<ComparisonCriterion>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        takeaway: Option<String>,
    },
    #[serde(rename = "S-T05")]
    ST05 {
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        intro: Option<String>,
        ordered_steps: Vec<OrderedStep>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    #[serde(rename = "S-T06")]
    ST06 {
        title: String,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
    },
    #[serde(rename = "S-T07")]
    ST07 {
        title: String,
        situation: String,
        application: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<String>,
    },
    #[serde(rename = "S-T08")]
    ST08 {
        title: String,
        key_points: Vec<SummaryKeyPoint>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        application_note: Option<String>,
    },
    #[serde(rename = "F-T01")]
    FT01 {
        question: String,
        answer: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    #[serde(rename = "F-T02")]
    FT02 {
        term: String,
        definition: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        distinction: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        example: Option<String>,
    },
    #[serde(rename = "F-T03")]
    FT03 {
        text: String,
        blanks: Vec<ClozeBlankAnswer>,
        mapping: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    #[serde(rename = "Q-T01")]
    QT01 {
        question: String,
        options: Vec<QaOption>,
        correct_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    #[serde(rename = "Q-T02")]
    QT02 {
        statement: String,
        correct: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    #[serde(rename = "Q-T03")]
    QT03 {
        question: String,
        reference_answer: String,
        criteria: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    #[serde(rename = "Q-T04")]
    QT04 {
        text: String,
        blanks: Vec<QaClozeBlank>,
        #[serde(default)]
        normalization: ClozeNormalization,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    #[serde(rename = "G-T01")]
    GT01 {
        pairs: Vec<MatchingPair>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    #[serde(rename = "G-T02")]
    GT02 {
        ordered_steps: Vec<OrderedStep>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    #[serde(rename = "G-T03")]
    GT03 {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        question_ref: Option<Id>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        question: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<Vec<QaOption>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        correct_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
    #[serde(rename = "G-T04")]
    GT04 {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cloze_ref: Option<Id>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sentence: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blanks: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        word_bank: Option<Vec<WordBankToken>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mapping: Option<BTreeMap<String, String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reuse_policy: Option<TokenReusePolicy>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explanation: Option<String>,
    },
}

impl TemplatePayload {
    pub fn template_id(&self) -> &'static str {
        match self {
            Self::ST01 { .. } => "S-T01",
            Self::ST02 { .. } => "S-T02",
            Self::ST03 { .. } => "S-T03",
            Self::ST04 { .. } => "S-T04",
            Self::ST05 { .. } => "S-T05",
            Self::ST06 { .. } => "S-T06",
            Self::ST07 { .. } => "S-T07",
            Self::ST08 { .. } => "S-T08",
            Self::FT01 { .. } => "F-T01",
            Self::FT02 { .. } => "F-T02",
            Self::FT03 { .. } => "F-T03",
            Self::QT01 { .. } => "Q-T01",
            Self::QT02 { .. } => "Q-T02",
            Self::QT03 { .. } => "Q-T03",
            Self::QT04 { .. } => "Q-T04",
            Self::GT01 { .. } => "G-T01",
            Self::GT02 { .. } => "G-T02",
            Self::GT03 { .. } => "G-T03",
            Self::GT04 { .. } => "G-T04",
        }
    }

    pub fn expected_entity_kind(&self) -> EntityKind {
        match self {
            Self::ST01 { .. }
            | Self::ST02 { .. }
            | Self::ST03 { .. }
            | Self::ST04 { .. }
            | Self::ST05 { .. }
            | Self::ST06 { .. }
            | Self::ST07 { .. }
            | Self::ST08 { .. } => EntityKind::Slide,
            Self::FT01 { .. } | Self::FT02 { .. } | Self::FT03 { .. } => EntityKind::Flashcard,
            Self::QT01 { .. } | Self::QT02 { .. } | Self::QT03 { .. } | Self::QT04 { .. } => {
                EntityKind::Question
            }
            Self::GT01 { .. } | Self::GT02 { .. } | Self::GT03 { .. } | Self::GT04 { .. } => {
                EntityKind::GameContent
            }
        }
    }
}

/// Deterministic canonical JSON hash (sorted keys + NFC normalized) for idempotency & revision checks
pub fn canonical_json_sha256(val: &Value) -> String {
    use sha2::{Digest, Sha256};
    let canonical = canonicalize_value(val);
    let serialized = serde_json::to_string(&canonical).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(serialized.as_bytes());
    hex::encode(hasher.finalize())
}

fn canonicalize_value(val: &Value) -> Value {
    use unicode_normalization::UnicodeNormalization;
    match val {
        Value::String(s) => Value::String(s.nfc().collect()),
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_value).collect()),
        Value::Object(map) => {
            let mut sorted: Vec<(&String, &Value)> = map.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            let mut out = serde_json::Map::new();
            for (k, v) in sorted {
                out.insert(k.nfc().collect(), canonicalize_value(v));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Search normalization: NFC -> NFD strip combining marks -> lowercase -> đ->d (search key only!)
pub fn normalize_search_key(input: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let lowered = input.nfc().collect::<String>().to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    for ch in lowered.nfd() {
        if unicode_normalization::char::is_combining_mark(ch) {
            continue;
        }
        if ch == 'đ' {
            out.push('d');
        } else {
            out.push(ch);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Canonical folder/topic display name normalization for case-insensitive NFC uniqueness
pub fn normalize_entity_name(input: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    input
        .nfc()
        .collect::<String>()
        .trim()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
