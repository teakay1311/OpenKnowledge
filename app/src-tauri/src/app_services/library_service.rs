use crate::app_services::bootstrap::AppBootstrap;
use crate::domain::knowledge_engine::OCR_ISSUE_TITLE_PREFIX;
use crate::domain::types::{
    canonical_json_sha256, normalize_entity_name, normalize_search_key, read_pdf_locator_exact,
    DomainError, EventEnvelope, Id, RevisionClass, SourceLocator, TemplatePayload, TopicKind,
    SYSTEM_UNCLASSIFIED_FOLDER_ID,
};
use crate::domain::validator::{
    classify_payload_change, compute_semantic_hash, validate_source_locator, validate_template_payload,
};
use crate::infra::db::{WriteContext,DbMeta};
use crate::infra::extractors::json_pkg::{
    KnowledgePackageV1, PackageNode, PackageSourceMeta, PackageSourceRef, PackageTopic,
    KNOWLEDGE_PACKAGE_SCHEMA_VERSION,
};
use crate::infra::blob_store::PinnedSourceBlob;
use crate::infra::extractors::{docx, extract_file, markdown, text, DocumentFormat};
use crate::infra::extractors::pdf_vision::{render_pdf_page_png,extract_pdf_page_text};
use base64::Engine;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const IMPACT_TOKEN_TTL_MS: i64 = 5 * 60 * 1000; // 5 minutes (Spec I §5)

// Keep issue-driven suspension consistent across publish and issue resolution.
fn has_open_blocking_issues(
    conn: &Connection,
    entity_id: &str,
    excluding_issue_id: Option<&str>,
) -> Result<bool, DomainError> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM review_issues WHERE target_entity_id=?1 AND state='open'
         AND reason_code IN ('incorrect','bad-answer','knowledge_wrong','answer_wrong')
         AND (?2 IS NULL OR id!=?2))",
        params![entity_id, excluding_issue_id],
        |r| r.get(0),
    )
    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))
}

fn issue_dependencies_valid(
    conn: &Connection,
    topic_id: &str,
    owner_id: &str,
    revision_id: Option<&str>,
) -> Result<bool, DomainError> {
    conn.query_row(
        "WITH RECURSIVE reachable(id) AS (
             SELECT d.target_entity_id FROM entities owner
             JOIN content_dependencies d ON d.owner_revision_id=COALESCE(?3, owner.current_revision_id)
             WHERE owner.id=?1 AND owner.topic_id=?2
             UNION
             SELECT d.target_entity_id FROM reachable r JOIN entities e ON e.id=r.id
             JOIN content_dependencies d ON d.owner_revision_id=e.current_revision_id
             WHERE e.topic_id=?2
         )
         SELECT NOT EXISTS(SELECT 1 FROM reachable WHERE id=?1)
           AND NOT EXISTS(
               SELECT 1 FROM entities owner
               JOIN content_dependencies d ON d.owner_revision_id=COALESCE(?3, owner.current_revision_id)
               LEFT JOIN entities target ON target.id=d.target_entity_id
               WHERE owner.id=?1 AND owner.topic_id=?2 AND
                 (target.id IS NULL OR target.topic_id!=?2 OR target.deleted_at IS NOT NULL
                  OR target.status!='valid'
                  OR (d.target_revision_id IS NOT target.current_revision_id
                      AND d.target_revision_id IS NOT target.recall_revision_id))
           )",
        params![owner_id, topic_id, revision_id], |row| row.get(0),
    ).map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))
}

// Only issue-proven suspensions may be recovered; content and learning history stay immutable.
fn recover_issue_dependents(ctx: &mut WriteContext<'_>, topic_id: &str, roots: &[String], now: i64) -> Result<Vec<String>, DomainError> {
    let mut queue = std::collections::VecDeque::from(roots.to_vec());
    let mut recovered = Vec::new();
    let mut expanded = std::collections::HashSet::new();
    while let Some(target) = queue.pop_front() {
        if !expanded.insert(target.clone()) { continue; }
        let children: Vec<(String,String,Option<String>)> = {
            let mut statement = ctx.tx.prepare("SELECT DISTINCT e.id,e.kind,r.payload_json FROM entities e
              JOIN topics t ON t.id=e.topic_id AND t.deleted_at IS NULL
              JOIN content_dependencies d ON d.owner_revision_id=e.current_revision_id
              LEFT JOIN content_revisions r ON r.id=e.current_revision_id
              WHERE e.topic_id=?1 AND e.deleted_at IS NULL AND e.status='suspended' AND d.target_entity_id=?2
              AND EXISTS(SELECT 1 FROM review_issues i WHERE i.target_entity_id=e.id AND i.state IN ('resolved','dismissed')
                AND i.reason_code IN ('incorrect','bad-answer','knowledge_wrong','answer_wrong')) ORDER BY e.id")
                .map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
            let rows = statement.query_map(params![topic_id,&target],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))
                .map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?
                .collect::<Result<_,_>>().map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
            rows
        };
        for (id,kind,raw) in children {
            if has_open_blocking_issues(&ctx.tx,&id,None)? { continue; }
            let valid = if kind=="ku" {
                raw.as_deref().and_then(|s|serde_json::from_str::<Value>(s).ok()).and_then(|v|v.get("statement").and_then(Value::as_str).map(|s|!s.trim().is_empty())).unwrap_or(false)
            } else {raw.as_deref().and_then(|s|serde_json::from_str::<TemplatePayload>(s).ok()).is_some_and(|p|validate_template_payload(&p).valid)};
            if !valid { continue; }
            if !issue_dependencies_valid(&ctx.tx, topic_id, &id, None)? { continue; }
            ctx.tx.execute("UPDATE entities SET status='valid',updated_at=?1 WHERE id=?2 AND status='suspended'",params![now,&id])
                .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
            recovered.push(id.clone()); queue.push_back(id);
        }
    }
    if !recovered.is_empty() {
        ctx.emit_event("knowledge.changed",json!({"topic_ids":[topic_id],"entity_ids":&recovered}));
        ctx.emit_event("learning.schedule_changed",json!({"topic_ids":[topic_id],"card_ids":&recovered}));
    }
    Ok(recovered)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueSuspensionRecovery {
    pub generation_id: String,
    pub topic_id: String,
    pub fingerprint: String,
    pub entity_ids: Vec<String>,
}

fn issue_recovery_manifest(conn: &Connection, generation: &str, topic: &str) -> Result<IssueSuspensionRecovery,DomainError> {
    let map_error=|e:rusqlite::Error|DomainError::new("READ_FAILED",e.to_string(),true);
    let active:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM topics WHERE id=?1 AND deleted_at IS NULL)",[topic],|r|r.get(0)).map_err(map_error)?;
    if !active {return Err(DomainError::not_found("CONTENT_NOT_FOUND","Chủ đề không còn tồn tại."));}
    let entities: Vec<(String,String,String,Option<i64>,Option<String>,Option<String>,Option<String>)> = {
        let mut statement=conn.prepare("SELECT e.id,e.kind,e.status,e.deleted_at,e.current_revision_id,e.recall_revision_id,r.payload_json FROM entities e LEFT JOIN content_revisions r ON r.id=e.current_revision_id WHERE e.topic_id=?1 ORDER BY e.id").map_err(map_error)?;
        let rows=statement.query_map([topic],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).map_err(map_error)?.collect::<Result<_,_>>().map_err(map_error)?; rows
    };
    let issues:Vec<(String,Option<String>,String,String,Option<String>)>={
        let mut statement=conn.prepare("SELECT id,target_entity_id,state,reason_code,target_revision_id FROM review_issues WHERE topic_id=?1 ORDER BY id").map_err(map_error)?;
        let rows=statement.query_map([topic],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).map_err(map_error)?.collect::<Result<_,_>>().map_err(map_error)?;rows
    };
    let dependencies:Vec<(String,String,String)>={
        let mut statement=conn.prepare("SELECT owner.id,d.target_entity_id,d.target_revision_id FROM entities owner JOIN content_dependencies d ON d.owner_revision_id=owner.current_revision_id WHERE owner.topic_id=?1 ORDER BY owner.id,d.target_entity_id,d.target_revision_id").map_err(map_error)?;
        let rows=statement.query_map([topic],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(map_error)?.collect::<Result<_,_>>().map_err(map_error)?;rows
    };
    let fingerprint=canonical_json_sha256(&json!({"entities":&entities,"issues":&issues,"dependencies":&dependencies}));
    let mut valid:std::collections::HashSet<String>=entities.iter().filter(|e|e.2=="valid"&&e.3.is_none()).map(|e|e.0.clone()).collect();
    let mut recovered=Vec::new();
    loop {
        let before=recovered.len();
        for (id,kind,status,deleted,_,_,raw) in &entities {
            if status!="suspended"||deleted.is_some()||valid.contains(id){continue;}
            let relevant=issues.iter().filter(|i|i.1.as_deref()==Some(id)&&matches!(i.3.as_str(),"incorrect"|"bad-answer"|"knowledge_wrong"|"answer_wrong")).collect::<Vec<_>>();
            if relevant.is_empty()||relevant.iter().any(|i|i.2=="open"){continue;}
            let payload_valid=if kind=="ku" {raw.as_deref().and_then(|v|serde_json::from_str::<Value>(v).ok()).is_some_and(|v|v.get("statement").and_then(Value::as_str).is_some_and(|t|!t.trim().is_empty()))}
              else {raw.as_deref().and_then(|v|serde_json::from_str::<TemplatePayload>(v).ok()).is_some_and(|p|validate_template_payload(&p).valid)};
            let links=dependencies.iter().filter(|d|&d.0==id).collect::<Vec<_>>();
            if !payload_valid||links.is_empty(){continue;}
            let links_valid=links.iter().all(|d|valid.contains(&d.1)&&entities.iter().find(|e|e.0==d.1).is_some_and(|e|e.3.is_none()&&(e.4.as_deref()==Some(&d.2)||e.5.as_deref()==Some(&d.2))));
            if links_valid{valid.insert(id.clone());recovered.push(id.clone());}
        }
        if before==recovered.len(){break;}
    }
    recovered.sort();Ok(IssueSuspensionRecovery{generation_id:generation.into(),topic_id:topic.into(),fingerprint,entity_ids:recovered})
}

#[derive(Debug, Clone)]
struct IssuedImpactToken {
    generation_id: String,
    action: String,
    scope_hash: String,
    expires_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactProjection {
    pub token: String,
    pub affected_ids: Vec<Id>,
    pub counts: BTreeMap<String, i64>,
    pub history_policy: String,
    pub revision_class: Option<RevisionClass>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderProjection {
    pub id: Id,
    pub name: String,
    pub topic_count: i64,
    pub is_system: bool,
    pub metadata_rev: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceDocProjection {
    pub id: Id,
    pub filename: String,
    pub format: String,
    pub byte_length: i64,
    pub page_count: Option<i64>,
    pub is_missing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EditorSourceSelection {
    pub source_version_id: Id,
    pub locator: SourceLocator,
    pub quote: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorSourceBlock {
    pub locator: SourceLocator,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentEditorDraft {
    pub payload: TemplatePayload,
    pub source_refs: Vec<EditorSourceSelection>,
}

struct EditorSource {
    sha: String,
    filename: String,
    format: String,
    page_count: Option<u32>,
}

fn read_editor_source(conn: &Connection, topic_id: &str, source_id: &str) -> Result<EditorSource, DomainError> {
    conn.query_row(
        "SELECT dv.blob_sha256, dv.filename, dv.format, dv.page_count
         FROM topic_documents td
         JOIN document_versions dv ON dv.id = td.source_version_id
         JOIN source_blobs sb ON sb.sha256 = dv.blob_sha256 AND sb.state = 'ready'
         JOIN topics t ON t.id = td.topic_id AND t.deleted_at IS NULL
         WHERE td.topic_id = ?1 AND dv.id = ?2 AND td.detached_at IS NULL AND dv.is_missing = 0",
        params![topic_id, source_id],
        |row| Ok(EditorSource { sha: row.get(0)?, filename: row.get(1)?, format: row.get(2)?, page_count: row.get(3)? }),
    )
    .optional()
    .map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))?
    .ok_or_else(editor_source_missing)
}

fn editor_source_missing() -> DomainError {
    DomainError::not_found("SOURCE_NOT_FOUND", "Tài liệu nguồn không còn khả dụng trong chủ đề.")
}

fn invalid_editor_locator() -> DomainError {
    DomainError::new("INVALID_LOCATOR", "Vị trí hoặc đoạn trích không khớp tài liệu nguồn.", false)
}

// Markdown and TXT use document offsets, whereas DOCX uses UTF-8 offsets within its extracted block.
fn editor_text_blocks(
    source: &EditorSource,
    path: &Path,
) -> Result<(crate::infra::extractors::ExtractedDocument, Option<String>), DomainError> {
    match source.format.as_str() {
        "markdown" => {
            let raw = markdown::read_markdown(path)?;
            let document = markdown::extract_markdown_str(&raw, &source.filename)?;
            Ok((document, Some(raw)))
        }
        "text" => {
            let raw = text::read_text_for_view(path)?;
            let document = text::extract_decoded_text(&raw, &source.filename);
            Ok((document, Some(raw)))
        }
        "docx" => Ok((docx::extract_docx(path, &source.filename)?, None)),
        _ => Err(invalid_editor_locator()),
    }
}

fn validate_editor_locator(
    source: &EditorSource,
    path: &Path,
    selection: &EditorSourceSelection,
) -> Result<(), DomainError> {
    let quote = selection.quote.as_deref();
    let matches_quote = |excerpt: &str| quote.is_none_or(|value| !value.is_empty() && excerpt.contains(value));
    let invalid = invalid_editor_locator;
    match &selection.locator {
        SourceLocator::PdfPage { page, block_id, .. } if source.format == "pdf" => {
            let page_count = source.page_count.ok_or_else(invalid)?;
            validate_source_locator(&selection.locator, Some(page_count), None)?;
            if let Some(block_id) = block_id {
                let pdf = extract_file(path, &source.filename, DocumentFormat::Pdf, None)?;
                let block = pdf.blocks.iter().find(|block| block.id == *block_id &&
                    matches!(&block.locator, SourceLocator::PdfPage { page: actual, .. } if actual == page))
                    .ok_or_else(invalid)?;
                if !matches_quote(&block.raw_text) { return Err(invalid()); }
            } else if quote.is_some() && !matches_quote(&extract_pdf_page_text(path, None, *page)?) {
                return Err(invalid());
            }
        }
        SourceLocator::TextBlock { block_id, start_byte, end_byte }
            if matches!(source.format.as_str(), "markdown" | "text" | "docx") =>
        {
            let (document, raw) = editor_text_blocks(source, path)?;
            let block = document.blocks.iter().find(|block| block.id == *block_id).ok_or_else(invalid)?;
            let SourceLocator::TextBlock { start_byte: start, end_byte: end, .. } = block.locator else {
                return Err(invalid());
            };
            let text = raw.as_deref().unwrap_or(&block.raw_text);
            validate_source_locator(&selection.locator, None, Some(text))?;
            if *start_byte < start || *end_byte > end || !matches_quote(&text[*start_byte..*end_byte]) {
                return Err(invalid());
            }
        }
        SourceLocator::JsonPointer { pointer } if source.format == "json" => {
            validate_source_locator(&selection.locator, None, None)?;
            if pointer.split('~').skip(1).any(|part| !part.starts_with(['0', '1'])) {
                return Err(invalid());
            }
            const MAX_SOURCE_JSON_BYTES: u64 = 64 * 1024 * 1024;
            let mut bytes = Vec::new();
            fs::File::open(path).and_then(|file| file.take(MAX_SOURCE_JSON_BYTES + 1).read_to_end(&mut bytes))
                .map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))?;
            if bytes.len() as u64 > MAX_SOURCE_JSON_BYTES { return Err(invalid()); }
            let document: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
            let value = document.pointer(pointer).ok_or_else(invalid)?;
            if let Some(quote) = quote {
                if value.as_str().is_none_or(|text| quote.is_empty() || !text.contains(quote)) {
                    return Err(invalid());
                }
            }
        }
        _ => return Err(invalid()),
    }
    Ok(())
}

fn parse_ref_ids(raw: Option<&str>) -> Vec<Id> {
    raw.and_then(|value| serde_json::from_str(value).ok()).unwrap_or_default()
}

fn read_editor_locator(raw: &str) -> Option<SourceLocator> {
    read_pdf_locator_exact(raw).or_else(|| serde_json::from_str(raw).ok())
}

fn draft_source_refs(conn: &Connection, ids: &[Id]) -> Result<Vec<EditorSourceSelection>, DomainError> {
    let mut refs = Vec::new();
    for id in ids {
        let row: (Id, String, Option<String>) = conn.query_row(
            "SELECT source_version_id, locator_json, quote FROM source_references WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|error| DomainError::new("INVALID_DRAFT", error.to_string(), false))?;
        let locator = read_editor_locator(&row.1).ok_or_else(invalid_editor_locator)?;
        refs.push(EditorSourceSelection { source_version_id: row.0, locator, quote: row.2 });
    }
    Ok(refs)
}

fn append_distinct_refs(target: &mut Vec<Id>, refs: impl IntoIterator<Item = Id>) {
    let mut seen: std::collections::HashSet<Id> = target.iter().cloned().collect();
    target.extend(refs.into_iter().filter(|id| seen.insert(id.clone())));
}

fn persist_editor_selections(
    conn: &Connection,
    topic_id: &str,
    selections: &[EditorSourceSelection],
    sources: &[(EditorSource, PinnedSourceBlob)],
    preferred_ids: &[Id],
    now: i64,
) -> Result<Vec<Id>, DomainError> {
    let mut refs = Vec::new();
    for (selection, (snapshot, pin)) in selections.iter().zip(sources) {
        let live = read_editor_source(conn, topic_id, &selection.source_version_id)?;
        if live.sha != snapshot.sha || live.format != snapshot.format ||
            live.page_count != snapshot.page_count || !pin.is_current() {
            return Err(editor_source_missing());
        }
        let locator = serde_json::to_string(&selection.locator).map_err(|_| invalid_editor_locator())?;
        let mut candidates = conn.prepare(
            "SELECT id, locator_json FROM source_references
             WHERE source_version_id = ?1 AND availability = 'available' AND quote COLLATE BINARY IS ?2
             ORDER BY id NOT IN (SELECT value FROM json_each(?3)), created_at, id",
        ).map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))?;
        let rows = candidates.query_map(
            params![selection.source_version_id, selection.quote, json!(preferred_ids).to_string()],
            |row| Ok((row.get::<_, Id>(0)?, row.get::<_, String>(1)?)),
        ).map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))?;
        let mut existing = None;
        for row in rows {
            let (id, stored_locator) = row.map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))?;
            if read_editor_locator(&stored_locator).as_ref() == Some(&selection.locator) {
                existing = Some(id);
                break;
            }
        }
        let id = if let Some(id) = existing {
            id
        } else {
            let id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO source_references (id, source_version_id, locator_json, quote, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, selection.source_version_id, locator, selection.quote, now],
            ).map_err(|error| DomainError::new("COMMIT_FAILED", error.to_string(), true))?;
            id
        };
        refs.push(id);
    }
    Ok(refs)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityNodeProjection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_title: Option<SystemTitleLabel>,
    pub id: Id,
    pub parent_id: Option<Id>,
    pub kind: String,
    pub template_id: Option<String>,
    pub sort_order: i64,
    pub current_revision_id: Option<Id>,
    pub status: String,
    pub title: String,
    pub payload: Value,
    pub completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practice_eligible: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewIssueProjection {
    pub id: Id,
    pub topic_id: Id,
    pub target_entity_id: Option<Id>,
    pub kind: String,
    pub reason_code: String,
    pub title: String,
    pub detail: String,
    pub state: String,
    pub old_payload: Option<Value>,
    pub proposed_payload: Option<Value>,
    pub old_text: Option<String>,
    pub proposed_text: Option<String>,
    pub source_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_context: Option<ReviewIssueSourceContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewIssueSourceContext {
    pub source_version_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<SourceLocator>,
    /// Needed by clients to open a non-PDF source using the same locator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

fn review_issue_source_context(
    old_payload: Option<&str>,
    legacy_source: Option<Id>,
    title: &str,
    reason: &str,
) -> Option<ReviewIssueSourceContext> {
    let (block_id, pdf_page) = read_source_issue_block(title, reason)?;
    if let Some(payload) = old_payload {
        #[derive(Deserialize)]
        struct StoredContext {
            source_version_id: Id,
            locator: Box<serde_json::value::RawValue>,
        }
        #[derive(Deserialize)]
        struct StoredIssue {
            ocr_source_context: StoredContext,
        }
        let StoredIssue { ocr_source_context: context } = serde_json::from_str(payload).ok()?;
        let locator = if let Some(page) = pdf_page {
            let locator = read_pdf_locator_exact(context.locator.get())?;
            matches!(&locator, SourceLocator::PdfPage { page: locator_page, block_id: Some(id), .. }
                if *locator_page == page && id == block_id).then_some(locator)?
        } else {
            let locator = serde_json::from_str(context.locator.get()).ok()?;
            matches!(&locator, SourceLocator::TextBlock { block_id: id, start_byte, end_byte }
                if id == block_id && start_byte < end_byte).then_some(locator)?
        };
        return Some(ReviewIssueSourceContext {
            source_version_id: context.source_version_id,
            locator: Some(locator),
            format: None,
        });
    }
    Some(ReviewIssueSourceContext {
        source_version_id: legacy_source?,
        locator: pdf_page.map(|page| SourceLocator::PdfPage {
            page,
            rects: Vec::new(),
            block_id: Some(block_id.to_owned()),
        }),
        format: None,
    })
}

fn read_source_issue_block<'a>(title: &'a str, reason: &str) -> Option<(&'a str, Option<u32>)> {
    let block_id = title.strip_prefix(OCR_ISSUE_TITLE_PREFIX)?.strip_suffix(')')?;
    let digits = |value: &str| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
        && (value.len() == 1 || !value.starts_with('0'));
    if let Some(suffix) = block_id.strip_prefix("md-b") {
        return (reason == "markdown_table_limit" && digits(suffix)).then_some((block_id, None));
    }
    if let Some(suffix) = block_id.strip_prefix("docx-tbl-") {
        return (reason == "docx_table_grid_inconsistent" && digits(suffix)).then_some((block_id, None));
    }
    let (page, suffix) = block_id.strip_prefix("pdf-p")?.split_once('-')?;
    let is_ocr_block = reason.starts_with("low_ocr_confidence_")
        && suffix.strip_prefix("ocr-").is_some_and(digits);
    if !digits(page) || !(is_ocr_block || (reason == "unreadable_scan_page" && suffix == "unresolved")) {
        return None;
    }
    let page: u32 = page.parse().ok()?;
    (page > 0).then_some((block_id, Some(page)))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicProjection {
    pub id: Id,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub catalogue_only: bool,
    pub folder_id: Id,
    pub folder_name: String,
    pub title: String,
    pub description: String,
    pub kind: String,
    pub metadata_rev: i64,
    pub completed_lessons: i64,
    pub valid_lessons: i64,
    pub readiness: String,
    pub open_issue_count: i64,
    pub last_access_at: Option<i64>,
    pub sources: Vec<SourceDocProjection>,
    pub entities: Vec<EntityNodeProjection>,
    pub issues: Vec<ReviewIssueProjection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHitProjection {
    pub entity_id: Id,
    pub topic_id: Id,
    pub group_kind: String,
    pub title: String,
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(default)]
    pub breadcrumb: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<SearchSnippet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_title: Option<SystemTitleLabel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemTitleLabel { pub prefix_key: String, pub suffix: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSnippet { pub text: String, pub matches: Vec<[usize; 2]> }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchCursor {
    pub query_key: String,
    pub generation_id: String,
    pub data_revision: i64,
    pub offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPageProjection { pub items: Vec<SearchHitProjection>, pub next_cursor: Option<SearchCursor> }

fn system_title_label(title: &str, template: Option<&str>, trusted: bool) -> Option<SystemTitleLabel> {
    if !trusted { return None; }
    let (prefix, key) = match template? {
        "F-T03" => ("Điền khuyết: ", "cloze"), "Q-T04" => ("Điền từ: ", "fill"),
        "G-T01" => ("Ghép cặp: ", "matching"), "Q-T01" => ("Trắc nghiệm: ", "mcq"),
        "G-T03" => ("Tìm đáp án: ", "find"), "G-T04" => ("Hoàn thiện: ", "complete"),
        "G-T02" => ("Sắp xếp: ", "ordering"), "Q-T02" => ("Đúng / Sai: ", "boolean"), _ => return None,
    };
    title.strip_prefix(prefix).filter(|suffix| !suffix.trim().is_empty())
        .map(|suffix| SystemTitleLabel { prefix_key: key.into(), suffix: suffix.into() })
}

fn search_snippet(text: String, query: &str) -> SearchSnippet {
    // Match normalized text, but return ranges in original UTF-16 code units for the UI.
    let mut normalized = String::new();
    let mut ranges: Vec<[usize; 2]> = Vec::new();
    let mut utf16 = 0;
    for character in text.chars() {
        let end = utf16 + character.len_utf16();
        let folded = if character.is_whitespace() { " ".into() } else { normalize_search_key(&character.to_string()) };
        if folded.is_empty() {
            if let Some(last) = ranges.last_mut() { last[1] = end; }
        } else {
            ranges.extend(std::iter::repeat_n([utf16, end], folded.len()));
            normalized.push_str(&folded);
        }
        utf16 = end;
    }
    let mut matches = Vec::new();
    for term in query.split_whitespace() {
        for (start, found) in normalized.match_indices(term) {
            if !found.is_empty() { matches.push([ranges[start][0], ranges[start + found.len() - 1][1]]); }
        }
    }
    matches.sort_unstable();
    let mut merged: Vec<[usize; 2]> = Vec::new();
    for range in matches {
        if let Some(last) = merged.last_mut().filter(|last| range[0] <= last[1]) { last[1] = last[1].max(range[1]); }
        else { merged.push(range); }
    }
    SearchSnippet { text, matches: merged }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcePageRender {
    pub source_version_id: Id,
    pub filename: String,
    pub format: String,
    pub page: u32,
    pub total_pages: u32,
    pub is_missing: bool,
    pub image_data_url: Option<String>,
    pub text_content: Option<String>,
}

pub struct LibraryService {
    boot: Arc<AppBootstrap>,
    tokens: Mutex<HashMap<String, IssuedImpactToken>>,
}

impl LibraryService {
    pub fn new(boot: Arc<AppBootstrap>) -> Self {
        Self {
            boot,
            tokens: Mutex::new(HashMap::new()),
        }
    }

    /// Read-only evidence for explicitly requested legacy recovery; never run at startup.
    pub fn plan_issue_suspension_recovery(&self, topic_id:&str)->Result<IssueSuspensionRecovery,DomainError>{
        self.boot.db.with_read(None,|conn,meta|issue_recovery_manifest(conn,&meta.generation_id,topic_id)).map(|(_,plan)|plan)
    }

    /// Caller must retain a verified backup and the reviewed evidence manifest before applying.
    pub fn apply_issue_suspension_recovery(&self, request_id:&str, manifest:&IssueSuspensionRecovery)->Result<(Vec<String>,Vec<EventEnvelope<Value>>),DomainError>{
        self.boot.require_ready_for_mutation()?;
        let(_,recovered,events)=self.boot.db.with_write(request_id,Some(&manifest.generation_id),"recover_issue_suspensions",manifest,|ctx|{
            let current=issue_recovery_manifest(&ctx.tx,&ctx.generation_id,&manifest.topic_id)?;
            if current.fingerprint!=manifest.fingerprint||current.entity_ids!=manifest.entity_ids{return Err(DomainError::conflict("REVISION_CONFLICT","Dữ liệu đã thay đổi sau khi lập bản kê phục hồi.",None));}
            let roots:Vec<String>={let mut statement=ctx.tx.prepare("SELECT id FROM entities WHERE topic_id=?1 AND deleted_at IS NULL AND status='valid' ORDER BY id").map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;let rows=statement.query_map([&manifest.topic_id],|r|r.get(0)).map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?.collect::<Result<_,_>>().map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;rows};
            let mut changed=recover_issue_dependents(ctx,&manifest.topic_id,&roots,WriteContext::now_ms())?;changed.sort();
            if changed!=manifest.entity_ids{return Err(DomainError::conflict("REVISION_CONFLICT","Không thể phục hồi đúng bản kê đã xác minh.",None));}
            Ok(changed)
        })?;Ok((recovered,events))
    }


    pub fn issue_impact_token(&self, generation_id: &str, action: &str, scope_payload: &Value) -> String {
        let token = Uuid::new_v4().to_string();
        let now = Utc::now().timestamp_millis();
        let entry = IssuedImpactToken {
            generation_id: generation_id.to_string(),
            action: action.to_string(),
            scope_hash: canonical_json_sha256(scope_payload),
            expires_at_ms: now + IMPACT_TOKEN_TTL_MS,
        };
        if let Ok(mut map) = self.tokens.lock() {
            // Prune expired tokens so map stays bounded (H-22)
            map.retain(|_, rec| rec.expires_at_ms >= now);
            map.insert(token.clone(), entry);
        }
        token
    }

    pub fn verify_impact_token(
        &self,
        token: &str,
        generation_id: &str,
        action: &str,
        scope_payload: &Value,
    ) -> Result<(), DomainError> {
        let mut map = self
            .tokens
            .lock()
            .map_err(|_| DomainError::new("INTERNAL_LOCK_ERROR", "impact token lock poisoned", true))?;
        let Some(rec) = map.get(token) else {
            return Err(DomainError::new("STALE_IMPACT", "confirmation token missing or expired", true));
        };
        let now = Utc::now().timestamp_millis();
        if rec.expires_at_ms < now
            || rec.generation_id != generation_id
            || rec.action != action
            || rec.scope_hash != canonical_json_sha256(scope_payload)
        {
            map.remove(token);
            return Err(DomainError::new("STALE_IMPACT", "impact changed; please re-confirm", true));
        }
        map.remove(token);
        Ok(())
    }

    pub fn list_folders(&self, generation: Option<&str>) -> Result<Vec<FolderProjection>, DomainError> {
        self.list_folders_versioned(generation).map(|(_,value)|value)
    }

    pub fn list_folders_versioned(&self,generation:Option<&str>) -> Result<(DbMeta,Vec<FolderProjection>),DomainError> {
        let (meta, list) = self.boot.db.with_read(generation, |conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT f.id, f.name, f.is_system, f.metadata_rev,
                            (SELECT COUNT(*) FROM topics t WHERE t.folder_id = f.id AND t.deleted_at IS NULL) AS tc
                     FROM folders f
                     WHERE f.deleted_at IS NULL
                     ORDER BY f.is_system DESC, f.name COLLATE NOCASE ASC",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(FolderProjection {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        is_system: r.get::<_, i64>(2)? == 1,
                        metadata_rev: r.get(3)?,
                        topic_count: r.get(4)?,
                    })
                })
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            Ok(rows)
        })?;
        Ok((meta, list))
    }

    pub fn create_folder(
        &self,
        request_id: &str,
        generation: Option<&str>,
        name: &str,
    ) -> Result<(FolderProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 100 {
            return Err(DomainError::new("INVALID_NAME", "Tên thư mục không hợp lệ.", false).with_field("name"));
        }
        let norm = normalize_entity_name(trimmed);
        let (_, folder, events) = self.boot.db.with_write(
            request_id,
            generation,
            "create_folder",
            &json!({ "name": trimmed }),
            |ctx| {
                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM folders WHERE normalized_name = ?1 AND deleted_at IS NULL",
                        [&norm],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên thư mục đã tồn tại.", false).with_field("name"));
                }
                let id = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT INTO folders (id, name, normalized_name, is_system, metadata_rev, created_at, updated_at)
                         VALUES (?1, ?2, ?3, 0, 1, ?4, ?4)",
                        params![&id, trimmed, &norm, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("library.metadata_changed", json!({ "folder_id": id, "subtype": "folder_created" }));
                Ok(FolderProjection {
                    id,
                    name: trimmed.to_string(),
                    topic_count: 0,
                    is_system: false,
                    metadata_rev: 1,
                })
            },
        )?;
        Ok((folder, events))
    }

    pub fn rename_folder(
        &self,
        request_id: &str,
        generation: Option<&str>,
        folder_id: &str,
        new_name: &str,
        expected_metadata_rev: Option<i64>,
    ) -> Result<(FolderProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if folder_id == SYSTEM_UNCLASSIFIED_FOLDER_ID {
            return Err(DomainError::new("SYSTEM_FOLDER_PROTECTED", "Không thể đổi tên thư mục hệ thống.", false));
        }
        let trimmed = new_name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 100 {
            return Err(DomainError::new("INVALID_NAME", "Tên thư mục không hợp lệ.", false).with_field("name"));
        }
        let norm = normalize_entity_name(trimmed);
        let (_, folder, events) = self.boot.db.with_write(
            request_id,
            generation,
            "rename_folder",
            &json!({ "folder_id": folder_id, "name": trimmed, "expected_metadata_rev": expected_metadata_rev }),
            |ctx| {
                let current_rev: i64 = ctx
                    .tx
                    .query_row(
                        "SELECT metadata_rev FROM folders WHERE id = ?1 AND is_system = 0 AND deleted_at IS NULL",
                        [folder_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("FOLDER_NOT_FOUND", "Không tìm thấy thư mục."))?;
                if let Some(expected) = expected_metadata_rev {
                    if current_rev != expected {
                        return Err(DomainError::new(
                            "REVISION_CONFLICT",
                            "Thư mục đã được cập nhật ở nơi khác. Hãy tải lại trước khi sửa.",
                            false,
                        ));
                    }
                }
                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM folders WHERE normalized_name = ?1 AND id != ?2 AND deleted_at IS NULL",
                        params![&norm, folder_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên thư mục đã tồn tại.", false).with_field("name"));
                }
                let now = WriteContext::now_ms();
                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE folders SET name = ?1, normalized_name = ?2, metadata_rev = metadata_rev + 1, updated_at = ?3
                         WHERE id = ?4 AND is_system = 0 AND deleted_at IS NULL",
                        params![trimmed, &norm, now, folder_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated == 0 {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Không tìm thấy thư mục."));
                }
                ctx.emit_event("library.metadata_changed", json!({ "folder_id": folder_id, "subtype": "folder_renamed" }));
                ctx.tx
                    .query_row(
                        "SELECT f.id, f.name, f.is_system, f.metadata_rev,
                                (SELECT COUNT(*) FROM topics t WHERE t.folder_id = f.id AND t.deleted_at IS NULL)
                         FROM folders f WHERE f.id = ?1",
                        [folder_id],
                        |r| {
                            Ok(FolderProjection {
                                id: r.get(0)?,
                                name: r.get(1)?,
                                is_system: r.get::<_, i64>(2)? == 1,
                                metadata_rev: r.get(3)?,
                                topic_count: r.get(4)?,
                            })
                        },
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))
            },
        )?;
        Ok((folder, events))
    }

    pub fn delete_folder(
        &self,
        request_id: &str,
        generation: Option<&str>,
        folder_id: &str,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if folder_id == SYSTEM_UNCLASSIFIED_FOLDER_ID {
            return Err(DomainError::new("SYSTEM_FOLDER_PROTECTED", "Không thể xóa thư mục hệ thống.", false));
        }
        let (_, moved_ids, events) = self.boot.db.with_write(
            request_id,
            generation,
            "delete_folder",
            &json!({ "folder_id": folder_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let mut stmt = ctx
                    .tx
                    .prepare("SELECT id, title FROM topics WHERE folder_id = ?1 AND deleted_at IS NULL")
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let topics_in_folder: Vec<(String, String)> = stmt
                    .query_map([folder_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                    .collect();
                drop(stmt);

                let mut moved = Vec::new();
                for (tid, title) in topics_in_folder {
                    let safe_title = unique_topic_title_in_folder(&ctx.tx, SYSTEM_UNCLASSIFIED_FOLDER_ID, &title, Some(&tid))?;
                    ctx.tx
                        .execute(
                            "UPDATE topics SET folder_id = ?1, title = ?2, normalized_name = ?3, metadata_rev = metadata_rev + 1, updated_at = ?4 WHERE id = ?5",
                            params![SYSTEM_UNCLASSIFIED_FOLDER_ID, &safe_title, normalize_entity_name(&safe_title), now, &tid],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    if safe_title != title {
                        let desc: String = ctx
                            .tx
                            .query_row("SELECT description FROM topics WHERE id = ?1", [&tid], |r| r.get(0))
                            .unwrap_or_default();
                        let _ = ctx.tx.execute("DELETE FROM search_fts WHERE entity_id = ?1 AND group_kind = 'topic'", [&tid]);
                        let _ = ctx.tx.execute(
                            "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                             VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                            params![&tid, &safe_title, normalize_search_key(&safe_title), &desc, normalize_search_key(&desc)],
                        );
                    }
                    moved.push(tid);
                }
                let deleted = ctx
                    .tx
                    .execute(
                        "UPDATE folders SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND is_system = 0 AND deleted_at IS NULL",
                        params![now, folder_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if deleted == 0 {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Không tìm thấy thư mục."));
                }
                ctx.emit_event("library.metadata_changed", json!({ "folder_id": folder_id, "moved_topic_ids": moved }));
                Ok(moved)
            },
        )?;
        Ok((moved_ids, events))
    }

    pub fn get_library_snapshot(
        &self,
        generation: Option<&str>,
        folder_id: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<TopicProjection>, DomainError> {
        self.get_library_snapshot_versioned(generation,folder_id,query).map(|(_,value)|value)
    }

    pub fn get_library_snapshot_versioned(&self,generation:Option<&str>,folder_id:Option<&str>,query:Option<&str>) -> Result<(DbMeta,Vec<TopicProjection>),DomainError> {
        self.get_library_catalogue_versioned(generation, folder_id, query, None)
    }

    pub fn get_library_catalogue_versioned(
        &self, generation: Option<&str>, folder_id: Option<&str>, query: Option<&str>,
        detail_ids: Option<&[Id]>,
    ) -> Result<(DbMeta, Vec<TopicProjection>), DomainError> {
        let (meta, topics) = self.boot.db.with_read(generation, |conn, _| {
            let mut stmt = conn
                .prepare(
                    "SELECT t.id, t.title, t.description
                     FROM topics t
                     LEFT JOIN topic_access ta ON ta.topic_id = t.id
                     WHERE t.deleted_at IS NULL
                       AND (?1 IS NULL OR ?1 = 'all' OR t.folder_id = ?1)
                     ORDER BY COALESCE(ta.last_access_at, t.updated_at) DESC, t.id ASC",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let rows: Vec<(String, String, String)> = stmt
                .query_map([folder_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            let q_norm = query.map(normalize_search_key).unwrap_or_default();
            let mut out = Vec::new();
            let mut gate_cache = crate::app_services::learning_service::GateEvalCache::default();
            let ids: Vec<String> = rows.into_iter().filter(|(_,title,description)| q_norm.is_empty()
                || normalize_search_key(title).contains(&q_norm) || normalize_search_key(description).contains(&q_norm))
                .map(|(id,_,_)|id).collect();
            let detail_ids = detail_ids.map(|ids| ids.to_vec()).map(|mut details| {
                // The learning tab uses the first topic when no topic is selected.
                if let Some(first) = ids.first() {
                    if !details.contains(first) { details.push(first.clone()); }
                }
                details
            });
            let topics = load_topic_projections(conn, &ids, detail_ids.as_deref())?;
            crate::app_services::learning_service::prime_topics_gate_cache(conn,&topics,&mut gate_cache)?;
            for mut topic in topics {
                redact_locked_topic_practice_cached(conn, &mut topic, &mut gate_cache)?;
                if topic.catalogue_only {
                    for node in &mut topic.entities {
                        if matches!(node.kind.as_str(), "flashcard" | "question" | "game_content") {
                            node.payload = json!({});
                        }
                    }
                    for issue in &mut topic.issues {
                        issue.old_payload = None;
                        issue.proposed_payload = None;
                        issue.old_text = None;
                        issue.proposed_text = None;
                    }
                }
                out.push(topic);
            }
            Ok(out)
        })?;
        Ok((meta, topics))
    }

    pub fn get_topic_detail(
        &self,
        generation: Option<&str>,
        topic_id: &str,
    ) -> Result<TopicProjection, DomainError> {
        self.get_topic_detail_with_mode(generation, topic_id, false)
    }

    pub fn get_topic_detail_with_mode(
        &self,
        generation: Option<&str>,
        topic_id: &str,
        for_editor: bool,
    ) -> Result<TopicProjection, DomainError> {
        self.get_topic_detail_with_mode_versioned(generation,topic_id,for_editor).map(|(_,value)|value)
    }

    pub fn get_topic_detail_with_mode_versioned(&self,generation:Option<&str>,topic_id:&str,for_editor:bool) -> Result<(DbMeta,TopicProjection),DomainError> {
        let (meta, proj) = self.boot.db.with_read(generation, |conn, _| {
            let mut proj = load_topic_projection(conn, topic_id)?;
            let mut gate_cache = crate::app_services::learning_service::GateEvalCache::default();
            crate::app_services::learning_service::prime_topic_gate_cache(conn,&proj,&mut gate_cache)?;
            project_topic_practice_cached(conn, &mut proj, &mut gate_cache, !for_editor)?;
            Ok(proj)
        })?;
        Ok((meta, proj))
    }

    pub fn create_topic(
        &self,
        request_id: &str,
        generation: Option<&str>,
        title: &str,
        description: &str,
        folder_id: Option<&str>,
    ) -> Result<(TopicProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let trimmed = title.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 160 {
            return Err(DomainError::new("INVALID_NAME", "Tên chủ đề không được để trống.", false).with_field("title"));
        }
        let target_folder = folder_id.unwrap_or(SYSTEM_UNCLASSIFIED_FOLDER_ID).to_string();
        let norm = normalize_entity_name(trimmed);
        let desc = description.trim().to_string();

        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "create_topic",
            &json!({ "title": trimmed, "description": desc, "folder_id": target_folder }),
            |ctx| {
                let folder_exists: bool = ctx
                    .tx
                    .query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE id = ?1 AND deleted_at IS NULL)", [&target_folder], |r| r.get::<_, i64>(0))
                    .unwrap_or(0)
                    == 1;
                if !folder_exists {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Thư mục đích không tồn tại."));
                }
                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM topics WHERE folder_id = ?1 AND normalized_name = ?2 AND deleted_at IS NULL",
                        params![&target_folder, &norm],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên chủ đề đã tồn tại trong thư mục này.", false).with_field("title"));
                }
                let tid = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT INTO topics (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                        params![&tid, &target_folder, trimmed, &norm, &desc, TopicKind::StandalonePractice.as_str(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.tx
                    .execute(
                        "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                         VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                        params![&tid, trimmed, normalize_search_key(trimmed), &desc, normalize_search_key(&desc)],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("library.metadata_changed", json!({ "topic_id": tid, "subtype": "topic_created" }));
                load_topic_projection(&ctx.tx, &tid)
            },
        )?;
        Ok((proj, events))
    }

    pub fn update_topic_metadata(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        title: &str,
        description: &str,
        expected_metadata_rev: Option<i64>,
    ) -> Result<(TopicProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let trimmed = title.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 160 {
            return Err(DomainError::new("INVALID_NAME", "Tên chủ đề không hợp lệ.", false).with_field("title"));
        }
        let norm = normalize_entity_name(trimmed);
        let desc = description.trim().to_string();

        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "update_topic_metadata",
            &json!({ "topic_id": topic_id, "title": trimmed, "description": desc, "expected_metadata_rev": expected_metadata_rev }),
            |ctx| {
                let (folder_id, current_rev): (String, i64) = ctx
                    .tx
                    .query_row(
                        "SELECT folder_id, metadata_rev FROM topics WHERE id = ?1 AND deleted_at IS NULL",
                        [topic_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "Không tìm thấy chủ đề."))?;
                if let Some(expected) = expected_metadata_rev {
                    if current_rev != expected {
                        return Err(DomainError::new(
                            "REVISION_CONFLICT",
                            "Chủ đề đã được cập nhật ở nơi khác. Hãy tải lại trước khi sửa.",
                            false,
                        ));
                    }
                }

                let dup: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM topics WHERE folder_id = ?1 AND normalized_name = ?2 AND id != ?3 AND deleted_at IS NULL",
                        params![&folder_id, &norm, topic_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if dup.is_some() {
                    return Err(DomainError::new("DUPLICATE_NAME", "Tên chủ đề đã tồn tại.", false).with_field("title"));
                }
                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "UPDATE topics SET title = ?1, normalized_name = ?2, description = ?3, metadata_rev = metadata_rev + 1, updated_at = ?4 WHERE id = ?5",
                        params![trimmed, &norm, &desc, now, topic_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                let _ = ctx.tx.execute("DELETE FROM search_fts WHERE entity_id = ?1 AND group_kind = 'topic'", [topic_id]);
                let _ = ctx.tx.execute(
                    "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                     VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                    params![topic_id, trimmed, normalize_search_key(trimmed), &desc, normalize_search_key(&desc)],
                );
                ctx.emit_event("library.metadata_changed", json!({ "topic_id": topic_id, "subtype": "metadata" }));
                let mut proj = load_topic_projection(&ctx.tx, topic_id)?;
                redact_locked_topic_practice(&ctx.tx, &mut proj)?;
                Ok(proj)
            },
        )?;
        Ok((proj, events))
    }

    pub fn move_topics(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_ids: &[Id],
        destination_folder_id: &str,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, moved, events) = self.boot.db.with_write(
            request_id,
            generation,
            "move_topics",
            &json!({ "topic_ids": topic_ids, "destination_folder_id": destination_folder_id }),
            |ctx| {
                let exists: Option<String> = ctx
                    .tx
                    .query_row("SELECT id FROM folders WHERE id = ?1 AND deleted_at IS NULL", [destination_folder_id], |r| r.get(0))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if exists.is_none() {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Thư mục đích không tồn tại."));
                }
                let now = WriteContext::now_ms();
                let mut out = Vec::new();
                for tid in topic_ids {
                    if let Some(title) = ctx
                        .tx
                        .query_row("SELECT title FROM topics WHERE id = ?1 AND deleted_at IS NULL", [tid], |r| r.get::<_, String>(0))
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    {
                        let safe = unique_topic_title_in_folder(&ctx.tx, destination_folder_id, &title, Some(tid))?;
                        ctx.tx
                            .execute(
                                "UPDATE topics SET folder_id = ?1, title = ?2, normalized_name = ?3, metadata_rev = metadata_rev + 1, updated_at = ?4 WHERE id = ?5",
                                params![destination_folder_id, &safe, normalize_entity_name(&safe), now, tid],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        if safe != title {
                            let desc: String = ctx
                                .tx
                                .query_row("SELECT description FROM topics WHERE id = ?1", [tid], |r| r.get(0))
                                .unwrap_or_default();
                            let _ = ctx.tx.execute("DELETE FROM search_fts WHERE entity_id = ?1 AND group_kind = 'topic'", [tid]);
                            let _ = ctx.tx.execute(
                                "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                                 VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                                params![tid, &safe, normalize_search_key(&safe), &desc, normalize_search_key(&desc)],
                            );
                        }
                        out.push(tid.clone());
                    }
                }
                ctx.emit_event("library.metadata_changed", json!({ "topic_ids": out, "folder_id": destination_folder_id }));
                Ok(out)
            },
        )?;
        Ok((moved, events))
    }

    /// Duplicate a topic cleanly (POP-10): remaps all entity/revision IDs, retains source links,
    /// NEVER copies FSRS schedules or learning progress.
    pub fn duplicate_topic(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        new_title: Option<&str>,
        target_folder_id: Option<&str>,
    ) -> Result<(TopicProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "duplicate_topic",
            &json!({ "topic_id": topic_id, "new_title": new_title, "target_folder_id": target_folder_id }),
            |ctx| {
                let (src_folder, src_title, src_desc, src_kind): (String, String, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT folder_id, title, description, kind FROM topics WHERE id = ?1 AND deleted_at IS NULL",
                        [topic_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "Không tìm thấy chủ đề."))?;

                let dest_folder = target_folder_id.unwrap_or(&src_folder).to_string();
                let folder_exists: bool = ctx
                    .tx
                    .query_row("SELECT EXISTS(SELECT 1 FROM folders WHERE id = ?1 AND deleted_at IS NULL)", [&dest_folder], |r| r.get::<_, i64>(0))
                    .unwrap_or(0)
                    == 1;
                if !folder_exists {
                    return Err(DomainError::not_found("FOLDER_NOT_FOUND", "Thư mục đích không tồn tại."));
                }
                let base_name = new_title
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("{} (Bản sao)", src_title));
                let unique_name = unique_topic_title_in_folder(&ctx.tx, &dest_folder, &base_name, None)?;
                let now = WriteContext::now_ms();
                let new_tid = Uuid::new_v4().to_string();

                ctx.tx
                    .execute(
                        "INSERT INTO topics (id, folder_id, title, normalized_name, description, kind, metadata_rev, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                        params![&new_tid, &dest_folder, &unique_name, normalize_entity_name(&unique_name), &src_desc, &src_kind, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                // Clone source links + index sources in search_fts
                let mut src_stmt = ctx
                    .tx
                    .prepare(
                        "SELECT td.source_version_id, dv.filename, dv.format
                         FROM topic_documents td
                         JOIN document_versions dv ON dv.id = td.source_version_id
                         WHERE td.topic_id = ?1 AND td.detached_at IS NULL",
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let sv_rows: Vec<(String, String, String)> = src_stmt
                    .query_map([topic_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                    .collect();
                drop(src_stmt);
                for (sv, fname, fmt) in sv_rows {
                    ctx.tx
                        .execute(
                            "INSERT OR IGNORE INTO topic_documents (topic_id, source_version_id, linked_at) VALUES (?1, ?2, ?3)",
                            params![&new_tid, &sv, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.tx
                        .execute(
                            "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                             VALUES (?1, ?2, 'source', ?3, ?4, ?5, '')",
                            params![&sv, &new_tid, &fname, normalize_search_key(&fname), &fmt],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                // Clone entities + current revisions in parent-first order
                let mut ent_stmt = ctx
                    .tx
                    .prepare(
                        "SELECT e.id, e.parent_id, e.kind, e.template_id, e.sort_order, e.status, e.origin,
                                COALESCE(cr.title, ''), COALESCE(cr.payload_json, '{}'), COALESCE(cr.payload_hash, ''), COALESCE(cr.semantic_hash, ''),
                                e.current_revision_id, COALESCE(cr.source_ref_ids_json, '[]'),
                                EXISTS(SELECT 1 FROM content_revisions history WHERE history.entity_id=e.id AND history.origin='user')
                         FROM entities e
                         LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                         WHERE e.topic_id = ?1 AND e.deleted_at IS NULL
                         ORDER BY CASE e.kind WHEN 'chapter' THEN 1 WHEN 'lesson' THEN 2 WHEN 'summary' THEN 3 WHEN 'ku' THEN 4 WHEN 'slide' THEN 5 ELSE 6 END, e.sort_order ASC",
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let rows: Vec<(String, Option<String>, String, Option<String>, i64, String, String, String, String, String, String, Option<String>, String, bool)> =
                    ent_stmt
                        .query_map([topic_id], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?))
                        })
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .filter_map(Result::ok)
                        .collect();
                drop(ent_stmt);

                let mut id_map: HashMap<String, String> = HashMap::new();
                for r in &rows {
                    id_map.insert(r.0.clone(), Uuid::new_v4().to_string());
                }
                let mut fts_cloned_entities: Vec<(String, String, String, String)> = Vec::new();
                let mut revision_map: HashMap<String, String> = HashMap::new();
                for (old_id, old_parent, kind, tpl, sort_order, status, origin, title, p_json, p_hash, s_hash, old_rev, source_refs, user_edited) in rows {
                    let revision_origin = if user_edited { "user" } else { origin.as_str() };
                    let new_eid = id_map[&old_id].clone();
                    let new_parent = old_parent.and_then(|p| id_map.get(&p).cloned());
                    let new_rev = Uuid::new_v4().to_string();
                    if matches!(kind.as_str(), "lesson" | "flashcard" | "question" | "game_content") {
                        let indexed_title = if matches!(tpl.as_deref(), Some("Q-T04" | "F-T03" | "G-T04")) {
                            ctx.tx.query_row(
                                "SELECT title_raw FROM search_fts
                                 WHERE entity_id = ?1 AND topic_id = ?2 AND group_kind = 'practice' LIMIT 1",
                                params![&old_id, topic_id],
                                |row| row.get::<_, String>(0),
                            )
                            .optional()
                            .map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))?
                        } else {
                            None
                        };
                        fts_cloned_entities.push((
                            new_eid.clone(),
                            kind.clone(),
                            indexed_title.unwrap_or_else(|| title.clone()),
                            tpl.clone().unwrap_or_else(|| unique_name.clone()),
                        ));
                    }
                    if let Some(old_rev) = &old_rev {
                        revision_map.insert(old_rev.clone(), new_rev.clone());
                    }
                    let remapped_payload = remap_payload_entity_refs(&p_json, &id_map);
                    let remapped_value: Option<Value> = serde_json::from_str(&remapped_payload).ok();
                    let remapped_p_hash = remapped_value
                        .as_ref()
                        .map(canonical_json_sha256)
                        .unwrap_or_else(|| p_hash.clone());
                    let remapped_s_hash = remapped_value
                        .as_ref()
                        .and_then(|v| serde_json::from_value::<TemplatePayload>(v.clone()).ok())
                        .map(|tpl| compute_semantic_hash(&tpl))
                        .unwrap_or_else(|| s_hash.clone());
                    ctx.tx
                        .execute(
                            "INSERT INTO entities (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, recall_revision_id, status, origin, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9, ?10, ?10)",
                            params![&new_eid, &new_tid, &new_parent, &kind, &tpl, sort_order, &new_rev, &status, &origin, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.tx
                        .execute(
                            "INSERT INTO content_revisions (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, source_ref_ids_json, created_at)
                             VALUES (?1, ?2, ?3, 'semantic', ?4, ?5, ?6, ?7, ?8, ?9)",
                            params![&new_rev, &new_eid, revision_origin, &title, &remapped_payload, &remapped_p_hash, &remapped_s_hash, &source_refs, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                // Keep graph links inside the duplicate instead of pointing back at the source topic.
                let deps: Vec<(String, String, String)> = {
                    let mut st = ctx.tx.prepare(
                        "SELECT d.owner_revision_id, d.target_entity_id, d.dep_kind
                         FROM content_dependencies d
                         JOIN content_revisions cr ON cr.id = d.owner_revision_id
                         JOIN entities e ON e.id = cr.entity_id
                         WHERE e.topic_id = ?1",
                    ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows: Result<Vec<(String, String, String)>, _> = st
                        .query_map([topic_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .collect();
                    rows.map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                };
                for (old_owner_rev, target_eid, dep_kind) in deps {
                    let Some(new_owner_rev) = revision_map.get(&old_owner_rev) else { continue };
                    let Some(new_target_eid) = id_map.get(&target_eid) else { continue };
                    let new_target_rev: Option<String> = ctx
                        .tx
                        .query_row(
                            "SELECT current_revision_id FROM entities WHERE id = ?1",
                            [new_target_eid],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    if let Some(new_target_rev) = new_target_rev {
                        ctx.tx
                            .execute(
                                "INSERT OR IGNORE INTO content_dependencies
                                 (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                                 VALUES (?1, ?2, ?3, ?4)",
                                params![new_owner_rev, new_target_eid, new_target_rev, dep_kind],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    }
                }

                // Keep open blockers and one closed blocker when a suspended dependent
                // needs that provenance to recover after its copied dependency is repaired.
                let copied_issues = {
                    let mut stmt = ctx.tx.prepare(
                        "WITH blockers AS (
                            SELECT i.target_entity_id, i.kind, i.reason_code, i.title, i.detail, i.state,
                                   ROW_NUMBER() OVER (
                                       PARTITION BY i.target_entity_id
                                       ORDER BY (i.state='open') DESC, i.updated_at DESC, i.id
                                   ) AS issue_rank
                            FROM review_issues i
                            JOIN entities e ON e.id=i.target_entity_id AND e.topic_id=i.topic_id
                            WHERE i.topic_id=?1 AND e.deleted_at IS NULL
                              AND i.reason_code IN ('incorrect','bad-answer','knowledge_wrong','answer_wrong')
                              AND i.kind NOT IN ('proposal','source')
                              AND (i.state='open' OR (i.state IN ('resolved','dismissed') AND e.status='suspended'
                                   AND EXISTS (SELECT 1 FROM content_dependencies d WHERE d.owner_revision_id=e.current_revision_id)))
                        )
                        SELECT target_entity_id,kind,reason_code,title,detail,state FROM blockers
                        WHERE state='open' OR issue_rank=1",
                    ).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows = stmt.query_map([topic_id], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?))
                    }).map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    rows.collect::<rusqlite::Result<Vec<_>>>()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                };
                for (old_entity, kind, reason, title, detail, state) in copied_issues {
                    let Some(new_entity) = id_map.get(&old_entity) else { continue };
                    ctx.tx.execute(
                        "INSERT INTO review_issues (id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,state,created_at,updated_at)
                         SELECT ?1,topic_id,id,current_revision_id,?2,?3,?4,?5,?6,?7,?7
                         FROM entities WHERE id=?8 AND topic_id=?9",
                        params![Uuid::new_v4().to_string(), kind, reason, title, detail, state, now, new_entity, &new_tid],
                    ).map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                ctx.tx
                    .execute(
                        "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
                         VALUES (?1, ?1, 'topic', ?2, ?3, ?4, ?5)",
                        params![&new_tid, &unique_name, normalize_search_key(&unique_name), &src_desc, normalize_search_key(&src_desc)],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                for (eid, ekind, etitle, esub) in fts_cloned_entities {
                    upsert_entity_search_fts(&ctx.tx, &new_tid, &eid, &ekind, &etitle, &esub)?;
                }

                ctx.emit_event("knowledge.changed", json!({ "topic_ids": [&new_tid], "subtype": "topic_duplicated" }));
                let mut proj = load_topic_projection(&ctx.tx, &new_tid)?;
                redact_locked_topic_practice(&ctx.tx, &mut proj)?;
                Ok(proj)
            },
        )?;
        Ok((proj, events))
    }

    fn compute_delete_topics_impact_state(
        conn: &Connection,
        topic_ids: &[Id],
    ) -> (Vec<Id>, BTreeMap<String, i64>) {
        let mut seen = std::collections::HashSet::new();
        let mut active_ids = Vec::new();
        let mut chapters = 0i64;
        let mut lessons = 0i64;
        let mut flashcards = 0i64;
        let mut questions = 0i64;
        let mut games = 0i64;
        for tid in topic_ids {
            if !seen.insert(tid.as_str()) {
                continue;
            }
            let alive: bool = conn
                .query_row("SELECT EXISTS(SELECT 1 FROM topics WHERE id = ?1 AND deleted_at IS NULL)", [tid], |r| r.get::<_, i64>(0))
                .unwrap_or(0)
                == 1;
            if !alive {
                continue;
            }
            active_ids.push(tid.clone());
            chapters += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'chapter' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
            lessons += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'lesson' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
            flashcards += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'flashcard' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
            questions += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'question' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
            games += conn.query_row("SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND kind = 'game_content' AND deleted_at IS NULL", [tid], |r| r.get::<_, i64>(0)).unwrap_or(0);
        }
        let mut map = BTreeMap::new();
        map.insert("topics".into(), active_ids.len() as i64);
        map.insert("chapters".into(), chapters);
        map.insert("lessons".into(), lessons);
        map.insert("flashcards".into(), flashcards);
        map.insert("questions".into(), questions);
        map.insert("games".into(), games);
        (active_ids, map)
    }

    pub fn get_delete_topics_impact(
        &self,
        generation: Option<&str>,
        topic_ids: &[Id],
    ) -> Result<ImpactProjection, DomainError> {
        let (meta, (active_ids, counts)) = self.boot.db.with_read(generation, |conn, _| {
            Ok(Self::compute_delete_topics_impact_state(conn, topic_ids))
        })?;
        // Bind token to deduplicated active topic_ids AND live entity counts so content changes trigger STALE_IMPACT (H-22)
        let token = self.issue_impact_token(
            &meta.generation_id,
            "delete_topics",
            &json!({ "topic_ids": &active_ids, "counts": &counts }),
        );
        Ok(ImpactProjection {
            token,
            affected_ids: active_ids,
            counts,
            history_policy: "Xóa vĩnh viễn lịch ôn FSRS và tiến độ của các chủ đề này; file gốc ngoài ứng dụng không bị ảnh hưởng.".into(),
            revision_class: None,
        })
    }

    pub fn delete_topics(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_ids: &[Id],
        impact_token: Option<&str>,
    ) -> Result<(Vec<Id>, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (meta, removed, mut events) = self.boot.db.with_write(
            request_id,
            generation,
            "delete_topics",
            &json!({ "topic_ids": topic_ids }),
            |ctx| {
                // Verify & consume impact token INSIDE with_write against live counts (H-22)
                let Some(tok) = impact_token.filter(|s| !s.trim().is_empty()) else {
                    return Err(DomainError::new("STALE_IMPACT", "Thiếu mã xác nhận xóa chủ đề.", true));
                };
                let (active_ids, live_counts) = Self::compute_delete_topics_impact_state(&ctx.tx, topic_ids);
                self.verify_impact_token(
                    tok,
                    &ctx.generation_id,
                    "delete_topics",
                    &json!({ "topic_ids": &active_ids, "counts": &live_counts }),
                )?;

                let now = WriteContext::now_ms();
                let mut out = Vec::new();
                for tid in topic_ids {
                    let n = ctx
                        .tx
                        .execute("UPDATE topics SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL", params![now, tid])
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    if n > 0 {
                        ctx.tx
                            .execute("UPDATE entities SET deleted_at = ?1 WHERE topic_id = ?2 AND deleted_at IS NULL", params![now, tid])
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute("DELETE FROM flashcard_schedules WHERE card_id IN (SELECT id FROM entities WHERE topic_id = ?1)", [tid])
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute("DELETE FROM topic_access WHERE topic_id = ?1", [tid])
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute("UPDATE learning_sessions SET status = 'invalidated', lease_id = NULL WHERE topic_id = ?1 AND status IN ('active', 'paused')", [tid])
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        // Also invalidate active/paused global sessions that contain items from the deleted topic
                        ctx.tx
                            .execute(
                                "UPDATE learning_sessions SET status = 'invalidated', lease_id = NULL
                                 WHERE scope_kind = 'global' AND status IN ('active', 'paused')
                                   AND id IN (
                                     SELECT DISTINCT si.session_id
                                     FROM session_items si
                                     JOIN entities e ON e.id = si.entity_id
                                     WHERE e.topic_id = ?1
                                   )",
                                [tid],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        ctx.tx
                            .execute("DELETE FROM search_fts WHERE topic_id = ?1", [tid])
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        out.push(tid.clone());
                    }
                }
                ctx.emit_event("topic.deleted", json!({ "topic_ids": out }));
                let gc_sql = format!(
                    "UPDATE source_blobs SET state = 'gc_pending'
                     WHERE state = 'ready'
                       AND NOT {}",
                    crate::infra::db::SOURCE_BLOB_IN_USE_PREDICATE.replace("sb.sha256", "source_blobs.sha256")
                );
                ctx.tx
                    .execute(&gc_sql, [])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                Ok(out)
            },
        )?;
        events.extend(self.boot.db.gc_pending_source_blobs_with_events(&self.boot.blobs, &meta.generation_id));
        Ok((removed, events))
    }

    fn pin_editor_source(
        &self,
        conn: &Connection,
        topic_id: &str,
        source_id: &str,
    ) -> Result<(EditorSource, PinnedSourceBlob), DomainError> {
        let source = read_editor_source(conn, topic_id, source_id)?;
        let pin = pin_source_for_read(&self.boot, Some(&source.sha))?.ok_or_else(editor_source_missing)?;
        Ok((source, pin))
    }

    pub fn editor_source_blocks(
        &self,
        generation: Option<&str>,
        topic_id: &str,
        source_id: &str,
    ) -> Result<(DbMeta, Vec<EditorSourceBlock>), DomainError> {
        let (meta, (source, pin)) = self.boot.db.with_read(generation, |conn, _| {
            self.pin_editor_source(conn, topic_id, source_id)
        })?;
        let (doc, _) = editor_text_blocks(&source, pin.path())?;
        let blocks = doc.blocks.into_iter().map(|block| EditorSourceBlock {
            preview: block.raw_text.chars().take(90).collect(),
            locator: block.locator,
        }).collect();
        self.boot.db.with_read(Some(&meta.generation_id), |conn, _| {
            read_editor_source(conn, topic_id, source_id)?;
            Ok(())
        })?;
        Ok((meta, blocks))
    }

    pub fn validate_editor_source_selection(
        &self,
        generation: Option<&str>,
        topic_id: &str,
        selection: &EditorSourceSelection,
    ) -> Result<DbMeta, DomainError> {
        let (meta, (source, pin)) = self.boot.db.with_read(generation, |conn, _| {
            self.pin_editor_source(conn, topic_id, &selection.source_version_id)
        })?;
        validate_editor_locator(&source, pin.path(), selection)?;
        self.boot.db.with_read(Some(&meta.generation_id), |conn, _| {
            let live = read_editor_source(conn, topic_id, &selection.source_version_id)?;
            if live.sha != source.sha || !pin.is_current() { return Err(editor_source_missing()); }
            Ok(())
        }).map(|(meta, ())| meta)
    }

    fn prepare_editor_selections(
        &self,
        generation: Option<&str>,
        entity_id: &str,
        selections: &[EditorSourceSelection],
    ) -> Result<(Option<Id>, Vec<(EditorSource, PinnedSourceBlob)>), DomainError> {
        if selections.is_empty() { return Ok((None, Vec::new())); }
        let (meta, sources) = self.boot.db.with_read(generation, |conn, _| {
            let topic: Id = conn.query_row(
                "SELECT topic_id FROM entities WHERE id = ?1 AND deleted_at IS NULL",
                [entity_id], |row| row.get(0),
            ).optional().map_err(|error| DomainError::new("READ_FAILED", error.to_string(), true))?
                .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy nội dung."))?;
            selections.iter().map(|selection| self.pin_editor_source(conn, &topic, &selection.source_version_id)).collect::<Result<Vec<_>, _>>()
        })?;
        for (selection, (source, pin)) in selections.iter().zip(&sources) {
            validate_editor_locator(source, pin.path(), selection)?;
        }
        Ok((Some(meta.generation_id), sources))
    }

    /// Load the private editor draft for an entity, if one exists.
    pub fn load_content_draft(
        &self,
        generation: Option<&str>,
        entity_id: &str,
    ) -> Result<Option<TemplatePayload>, DomainError> {
        self.load_content_draft_versioned(generation, entity_id, None).map(|(_, value)| value)
    }

    pub fn load_content_draft_versioned(
        &self,
        generation: Option<&str>,
        entity_id: &str,
        expected_revision_id: Option<&str>,
    ) -> Result<(DbMeta, Option<TemplatePayload>), DomainError> {
        self.read_content_draft(generation, entity_id, expected_revision_id, false)
            .map(|(meta, draft)| (meta, draft.map(|draft| draft.payload)))
    }

    pub fn load_content_editor_draft(
        &self,
        generation: Option<&str>,
        entity_id: &str,
        expected_revision_id: &str,
    ) -> Result<(DbMeta, Option<ContentEditorDraft>), DomainError> {
        self.read_content_draft(generation, entity_id, Some(expected_revision_id), true)
    }

    fn read_content_draft(
        &self,
        generation: Option<&str>,
        entity_id: &str,
        expected_revision_id: Option<&str>,
        include_refs: bool,
    ) -> Result<(DbMeta, Option<ContentEditorDraft>), DomainError> {
        let (meta, payload) = self.boot.db.with_read(generation, |conn, _| {
            let row: Option<(Option<String>, Option<String>, Option<String>, Option<String>)> = conn
                .query_row(
                    "SELECT e.current_revision_id, d.base_revision_id, d.payload_json, d.source_ref_ids_json
                     FROM entities e LEFT JOIN content_drafts d ON d.entity_id = e.id
                     WHERE e.id = ?1 AND e.deleted_at IS NULL",
                    [entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let Some((current, base, raw, refs)) = row else {
                return if expected_revision_id.is_some() {
                    Err(DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy mục nội dung để đọc bản nháp."))
                } else {
                    Ok(None)
                };
            };
            if expected_revision_id.is_some_and(|expected|
                current.as_deref() != Some(expected) || (raw.is_some() && base.as_deref() != Some(expected))
            ) {
                return Err(DomainError::conflict("REVISION_CONFLICT", "Bản nháp không cùng phiên bản với nội dung đang mở.", None));
            }
            let Some(raw) = raw else { return Ok(None); };
            let payload = serde_json::from_str(&raw)
                .map_err(|error| DomainError::new("INVALID_DRAFT", error.to_string(), false))?;
            let source_refs = if include_refs {
                draft_source_refs(conn, &parse_ref_ids(refs.as_deref()))?
            } else {
                Vec::new()
            };
            Ok(Some(ContentEditorDraft { payload, source_refs }))
        })?;
        Ok((meta, payload))
    }

    /// Save a draft in the private advanced content editor (never publishes or mutates progress).
    pub fn save_content_draft(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        payload: &TemplatePayload,
    ) -> Result<(Id, Vec<EventEnvelope<Value>>), DomainError> {
        self.save_content_draft_checked(request_id,generation,entity_id,payload,None)
    }

    pub fn save_content_draft_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        payload: &TemplatePayload,
        expected_revision_id: Option<&str>,
    ) -> Result<(Id, Vec<EventEnvelope<Value>>), DomainError> {
        self.save_content_draft_with_sources(request_id, generation, entity_id, payload, expected_revision_id, &[])
    }

    pub fn save_content_draft_with_sources(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        payload: &TemplatePayload,
        expected_revision_id: Option<&str>,
        selections: &[EditorSourceSelection],
    ) -> Result<(Id, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if !selections.is_empty() && expected_revision_id.is_none() {
            return Err(DomainError::invalid_input("expected_revision_id", "Thiếu phiên bản gốc của bản nháp."));
        }
        let prepared = self.prepare_editor_selections(generation, entity_id, selections);
        let prepared_generation = prepared.as_ref().ok().and_then(|(id, _)| id.clone());
        let generation = prepared_generation.as_deref().or(generation);
        let mut operation_payload=json!({ "entity_id": entity_id, "payload": payload });
        if let Some(expected)=expected_revision_id {operation_payload["expected_revision_id"]=json!(expected);}
        if !selections.is_empty() { operation_payload["source_selections"] = json!(selections); }
        let (_, draft_id, events) = self.boot.db.with_write(
            request_id,
            generation,
            "save_content_draft",
            &operation_payload,
            |ctx| {
                // Reject soft-deleted or nonexistent entities with CONTENT_NOT_FOUND (M-24)
                let (topic_id, base_rev, draft_base, existing_refs, published_refs): (Id, Option<Id>, Option<Id>, Option<String>, Option<String>) = ctx
                    .tx
                    .query_row("SELECT e.topic_id, e.current_revision_id, d.base_revision_id, d.source_ref_ids_json, cr.source_ref_ids_json
                                FROM entities e JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
                                LEFT JOIN content_drafts d ON d.entity_id = e.id
                                LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                                WHERE e.id = ?1 AND e.deleted_at IS NULL",
                        [entity_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy mục nội dung để lưu nháp."))?;
                if expected_revision_id.is_some_and(|expected| base_rev.as_deref()!=Some(expected)) {
                    return Err(DomainError::conflict("REVISION_CONFLICT","Nội dung đã thay đổi kể từ khi mở trình sửa.",None));
                }
                let did = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                let mut refs = parse_ref_ids(existing_refs.as_deref());
                if !refs.is_empty() && draft_base != base_rev {
                    return Err(DomainError::conflict("REVISION_CONFLICT", "Bản nháp có tham chiếu từ phiên bản cũ.", None));
                }
                let (_, sources) = prepared?;
                let mut preferred_ids = parse_ref_ids(published_refs.as_deref());
                append_distinct_refs(&mut preferred_ids, refs.iter().cloned());
                let selected = persist_editor_selections(&ctx.tx, &topic_id, selections, &sources, &preferred_ids, now)?;
                append_distinct_refs(&mut refs, selected);
                let p_json = serde_json::to_string(payload).unwrap();
                let persisted_id: String = ctx
                    .tx
                    .query_row(
                        "INSERT INTO content_drafts (id, entity_id, base_revision_id, payload_json, source_ref_ids_json, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                         ON CONFLICT(entity_id) DO UPDATE SET base_revision_id = excluded.base_revision_id, payload_json = excluded.payload_json, source_ref_ids_json = excluded.source_ref_ids_json, updated_at = excluded.updated_at
                         RETURNING id",
                        params![&did, entity_id, base_rev, &p_json, json!(refs).to_string(), now],
                        |r| r.get(0),
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                Ok(persisted_id)
            },
        )?;
        Ok((draft_id, events))
    }

    /// Publish a validated template revision atomically (POP-13/14/15/16/19):
    /// Classifies cosmetic vs semantic; on semantic change resets affected FSRS schedule once
    /// and updates `recall_revision_id` (preserving historical `review_events`).
    pub fn publish_content_revision(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        title: &str,
        payload: &TemplatePayload,
    ) -> Result<(EntityNodeProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.publish_content_revision_checked(request_id,generation,entity_id,title,payload,None)
    }

    pub fn publish_content_revision_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        title: &str,
        payload: &TemplatePayload,
        expected_revision_id: Option<&str>,
    ) -> Result<(EntityNodeProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.publish_content_revision_with_sources(request_id, generation, entity_id, title, payload, expected_revision_id, &[])
    }

    pub fn publish_content_revision_with_sources(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        title: &str,
        payload: &TemplatePayload,
        expected_revision_id: Option<&str>,
        selections: &[EditorSourceSelection],
    ) -> Result<(EntityNodeProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if title.trim().is_empty() {
            return Err(DomainError::invalid_input("title", "Tiêu đề không được để trống."));
        }
        validate_template_payload(payload).into_domain_error()?;

        if !selections.is_empty() && expected_revision_id.is_none() {
            return Err(DomainError::invalid_input("expected_revision_id", "Thiếu phiên bản gốc của bản nháp."));
        }
        let prepared = self.prepare_editor_selections(generation, entity_id, selections);
        let prepared_generation = prepared.as_ref().ok().and_then(|(id, _)| id.clone());
        let generation = prepared_generation.as_deref().or(generation);
        let mut operation_payload=json!({ "entity_id": entity_id, "title": title, "payload": payload });
        if let Some(expected)=expected_revision_id {operation_payload["expected_revision_id"]=json!(expected);}
        if !selections.is_empty() { operation_payload["source_selections"] = json!(selections); }
        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "publish_content_revision",
            &operation_payload,
            |ctx| {
                let (topic_id, parent_id, kind, sort_order, cur_rev_opt, old_json_opt, old_refs, draft_base, draft_refs): (String, Option<String>, String, i64, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>) = ctx
                    .tx
                    .query_row(
                        "SELECT e.topic_id, e.parent_id, e.kind, e.sort_order, e.current_revision_id, cr.payload_json, cr.source_ref_ids_json, d.base_revision_id, d.source_ref_ids_json
                         FROM entities e
                         LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                         JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
                         LEFT JOIN content_drafts d ON d.entity_id = e.id
                         WHERE e.id = ?1 AND e.deleted_at IS NULL",
                        [entity_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy nội dung."))?;

                if expected_revision_id.is_some_and(|expected| cur_rev_opt.as_deref()!=Some(expected)) {
                    return Err(DomainError::conflict("REVISION_CONFLICT","Nội dung đã thay đổi kể từ khi mở trình sửa.",None));
                }
                let expected_kind = payload.expected_entity_kind().as_str();
                let kind_ok = expected_kind == kind.as_str()
                    || (matches!(payload, TemplatePayload::ST08 { .. })
                        && matches!(kind.as_str(), "summary" | "chapter_summary"));
                if !kind_ok {
                    return Err(DomainError::invalid_input(
                        "payload",
                        &format!("Template '{}' không khớp loại nội dung '{}'.", payload.template_id(), kind),
                    ));
                }

                let rev_class = old_json_opt
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<TemplatePayload>(s).ok())
                    .map(|old_p| classify_payload_change(&old_p, payload))
                    .unwrap_or(RevisionClass::Semantic);

                let new_rev = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                let p_json = serde_json::to_string(payload).unwrap();
                let s_hash = compute_semantic_hash(payload);
                let mut refs = Vec::new();
                append_distinct_refs(&mut refs, parse_ref_ids(old_refs.as_deref()));
                let draft_refs = parse_ref_ids(draft_refs.as_deref());
                if !draft_refs.is_empty() && draft_base != cur_rev_opt {
                    return Err(DomainError::conflict("REVISION_CONFLICT", "Bản nháp có tham chiếu từ phiên bản cũ.", None));
                }
                append_distinct_refs(&mut refs, draft_refs);
                let (_, sources) = prepared?;
                let selected = persist_editor_selections(&ctx.tx, &topic_id, selections, &sources, &refs, now)?;
                append_distinct_refs(&mut refs, selected);
                let rc_str = match rev_class {
                    RevisionClass::Metadata => "metadata",
                    RevisionClass::Cosmetic => "cosmetic",
                    RevisionClass::Semantic => "semantic",
                    RevisionClass::Structural => "structural",
                };

                ctx.tx
                    .execute(
                        "INSERT INTO content_revisions
                         (id, entity_id, base_revision_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, source_ref_ids_json, created_at)
                         VALUES (?1, ?2, ?3, 'user', ?4, ?5, ?6, ?7, ?7, ?8, ?9)",
                        params![&new_rev, entity_id, &cur_rev_opt, rc_str, title.trim(), &p_json, &s_hash, json!(refs).to_string(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if let Some(ref prev_rev) = cur_rev_opt {
                    let _ = ctx.tx.execute(
                        "INSERT OR IGNORE INTO content_dependencies (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                         SELECT ?1, target_entity_id, target_revision_id, dep_kind
                         FROM content_dependencies
                         WHERE owner_revision_id = ?2 AND dep_kind != 'linked_item'",
                        params![&new_rev, prev_rev],
                    );
                }
                sync_linked_item_dependencies(&ctx.tx, &topic_id, entity_id, &new_rev, payload)?;

                let published_status = if has_open_blocking_issues(&ctx.tx,entity_id,None)? { "suspended" } else { "valid" };
                let is_semantic = matches!(rev_class, RevisionClass::Semantic | RevisionClass::Structural);
                if is_semantic {
                    ctx.tx
                        .execute(
                            "UPDATE entities
                             SET template_id = ?1, current_revision_id = ?2, recall_revision_id = ?2,
                                 origin = 'user', status = ?5, updated_at = ?3
                             WHERE id = ?4",
                            params![payload.template_id(), &new_rev, now, entity_id, published_status],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    // Semantic recall target change resets active schedule once (history preserved!) and invalidates paused/active sessions (H-09)
                    if kind == "flashcard" {
                        let _ = ctx.tx.execute("DELETE FROM flashcard_schedules WHERE card_id = ?1", [entity_id]);
                        ctx.emit_event("learning.schedule_changed", json!({ "card_ids": [entity_id], "topic_ids": [&topic_id] }));
                    } else if kind == "slide" {
                        if let Some(ref lesson_id) = parent_id {
                            let _ = ctx.tx.execute("DELETE FROM lesson_progress WHERE lesson_id = ?1", [lesson_id]);
                        }
                    } else if kind == "summary" {
                        ctx.tx.execute("UPDATE chapter_progress SET summary_completed_at=NULL,summary_revision_id=NULL WHERE chapter_id=?1",[&parent_id])
                            .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                    }
                    crate::app_services::learning_service::invalidate_entity_in_sessions(ctx, entity_id, now)?;
                } else {
                    // Cosmetic edits preserve open blocking issues and the existing recall target.
                    ctx.tx
                        .execute(
                            "UPDATE entities
                             SET template_id = ?1, current_revision_id = ?2, origin = 'user', status = ?5, updated_at = ?3
                             WHERE id = ?4",
                            params![payload.template_id(), &new_rev, now, entity_id, published_status],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                recover_issue_dependents(ctx, &topic_id, &[entity_id.to_string()], now)?;
                ctx.tx.execute("DELETE FROM content_drafts WHERE entity_id = ?1", [entity_id])
                    .map_err(|error| DomainError::new("COMMIT_FAILED", error.to_string(), true))?;
                upsert_entity_search_fts(&ctx.tx, &topic_id, entity_id, &kind, title.trim(), payload.template_id())?;
                let completed: bool = if kind == "summary" {
                    let completed = if let Some(chapter) = parent_id.as_deref() {
                        crate::app_services::learning_service::summary_is_completed(&ctx.tx, chapter)?
                    } else { false };
                    if completed && !is_semantic {
                        ctx.tx.execute("UPDATE chapter_progress SET summary_revision_id=?1 WHERE chapter_id=?2", params![&new_rev,&parent_id])
                            .map_err(|e| DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                    }
                    completed
                } else if kind == "slide" {
                    if let Some(ref lesson_id) = parent_id {
                        ctx.tx
                            .query_row(
                                "SELECT EXISTS(SELECT 1 FROM lesson_progress lp JOIN entities le ON le.id = lp.lesson_id WHERE lp.lesson_id = ?1 AND lp.completed_revision_id = le.current_revision_id)",
                                [lesson_id],
                                |r| r.get::<_, i64>(0),
                            )
                            .unwrap_or(0)
                            == 1
                    } else {
                        false
                    }
                } else {
                    ctx.tx
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM lesson_progress WHERE lesson_id = ?1 AND completed_revision_id = ?2)",
                            params![entity_id, &new_rev],
                            |r| r.get::<_, i64>(0),
                        )
                        .unwrap_or(0)
                        == 1
                };
                ctx.emit_event(
                    "knowledge.changed",
                    json!({ "topic_ids": [&topic_id], "entity_ids": [entity_id], "revision_class": rc_str }),
                );

                Ok(EntityNodeProjection {
                    system_title: None,
                practice_eligible: None,
                    id: entity_id.to_string(),
                    parent_id,
                    kind,
                    template_id: Some(payload.template_id().to_string()),
                    sort_order,
                    current_revision_id: Some(new_rev),
                    status: published_status.into(),
                    title: title.trim().to_string(),
                    payload: serde_json::to_value(payload).unwrap(),
                    completed,
                })
            },
        )?;
        Ok((proj, events))
    }

    pub fn detach_source(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        source_version_id: &str,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (meta, ok, mut events) = self.boot.db.with_write(
            request_id,
            generation,
            "detach_source",
            &json!({ "topic_id": topic_id, "source_version_id": source_version_id }),
            |ctx| {
                let now = WriteContext::now_ms();
                let n = ctx
                    .tx
                    .execute(
                        "UPDATE topic_documents SET detached_at = ?1 WHERE topic_id = ?2 AND source_version_id = ?3 AND detached_at IS NULL",
                        params![now, topic_id, source_version_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if n > 0 {
                    ctx.tx
                        .execute(
                            "DELETE FROM search_fts WHERE topic_id = ?1 AND entity_id = ?2 AND group_kind = 'source'",
                            params![topic_id, source_version_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    let gc_sql = format!(
                        "UPDATE source_blobs SET state = 'gc_pending'
                         WHERE state = 'ready'
                           AND NOT {}",
                        crate::infra::db::SOURCE_BLOB_IN_USE_PREDICATE.replace("sb.sha256", "source_blobs.sha256")
                    );
                    ctx.tx
                        .execute(&gc_sql, [])
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.emit_event("library.metadata_changed", json!({ "topic_id": topic_id, "detached_source": source_version_id }));
                }
                Ok(n > 0)
            },
        )?;
        if ok {
            events.extend(self.boot.db.gc_pending_source_blobs_with_events(&self.boot.blobs, &meta.generation_id));
        }
        Ok((ok, events))
    }

    pub fn resolve_or_dismiss_issue(
        &self,
        request_id: &str,
        generation: Option<&str>,
        issue_id: &str,
        action: &str, // "apply" | "resolve" | "dismiss"
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if !matches!(action, "apply" | "resolve" | "dismiss") {
            return Err(DomainError::invalid_input("action", "action phải là 'apply', 'resolve' hoặc 'dismiss'."));
        }
        let next_state = if action == "dismiss" { "dismissed" } else { "resolved" };
        let (_, done, events) = self.boot.db.with_write(
            request_id,
            generation,
            "resolve_review_issue",
            &json!({ "issue_id": issue_id, "action": action }),
            |ctx| {
                let (topic_id, target_eid, target_rev, issue_kind, issue_state, prop_json, issue_reason, dependency_snapshot): (
                    String,
                    Option<String>,
                    Option<String>,
                    String,
                    String,
                    Option<String>,
                    String,
                    Option<String>,
                ) = ctx
                    .tx
                    .query_row(
                        "SELECT ri.topic_id, ri.target_entity_id, ri.target_revision_id, ri.kind, ri.state, ri.proposed_payload_json, ri.reason_code, ri.proposal_dependencies_json
                         FROM review_issues ri JOIN topics t ON t.id=ri.topic_id AND t.deleted_at IS NULL WHERE ri.id = ?1",
                        [issue_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy mục cần kiểm tra."))?;

                if action == "apply" && issue_kind != "proposal" {
                    return Err(DomainError::invalid_input("action", "Chỉ có thể áp dụng đề xuất."));
                }

                if issue_state != "open" && !(issue_state == next_state && action != "apply") {
                    return Err(DomainError::conflict("STALE_STATE", "Mục cần kiểm tra này đã được xử lý trước đó.", None));
                }

                let now = WriteContext::now_ms();
                if action == "apply" {
                    let eid = target_eid
                        .as_deref()
                        .ok_or_else(|| DomainError::invalid_input("issue", "Đề xuất không gắn với nội dung để áp dụng."))?;
                    let raw_prop = prop_json
                        .as_deref()
                        .ok_or_else(|| DomainError::invalid_input("issue", "Đề xuất không có nội dung để áp dụng."))?;
                    let tpl = serde_json::from_str::<TemplatePayload>(raw_prop).map_err(|_| {
                        DomainError::invalid_input("proposal", "Nội dung đề xuất không hợp lệ và không thể áp dụng.")
                    })?;
                    validate_template_payload(&tpl).into_domain_error()?;
                    let cur_rev_and_title: Option<(Option<String>, Option<String>)> = ctx
                        .tx
                        .query_row(
                            "SELECT e.current_revision_id, cr.title
                             FROM entities e
                             LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                             WHERE e.id = ?1 AND e.topic_id = ?2 AND e.deleted_at IS NULL",
                            params![eid, &topic_id],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let (cur_rev, prev_title) = cur_rev_and_title.unwrap_or((None, None));
                    if cur_rev.is_none() || target_rev.as_deref() != cur_rev.as_deref() {
                        return Err(DomainError::conflict(
                            "STALE_PROPOSAL",
                            "Nội dung đã thay đổi kể từ khi đề xuất được tạo. Hãy tổng hợp lại để nhận đề xuất mới.",
                            None,
                        ));
                    }
                    let cur_rev = cur_rev.unwrap();
                    let (kind, parent_id): (String, Option<String>) = ctx
                        .tx
                        .query_row("SELECT kind, parent_id FROM entities WHERE id = ?1", [eid], |r| Ok((r.get(0)?, r.get(1)?)))
                        .unwrap_or_else(|_| (String::new(), None));
                    let expected_kind = tpl.expected_entity_kind().as_str();
                    let kind_ok = expected_kind == kind.as_str()
                        || (matches!(tpl, TemplatePayload::ST08 { .. }) && kind == "summary");
                    if !kind_ok {
                        return Err(DomainError::invalid_input(
                            "payload",
                            "Loại nội dung đề xuất không khớp với thực thể đích.",
                        ));
                    }
                    let proposal_kus = if issue_reason == "reprocess_proposal" {
                        crate::app_services::import_service::validate_proposal_dependencies(
                            &ctx.tx, &topic_id, &tpl, dependency_snapshot.as_deref(),
                        )?
                    } else { None };
                    let new_rev = Uuid::new_v4().to_string();
                    let p_json = serde_json::to_string(&tpl).unwrap();
                    let s_hash = compute_semantic_hash(&tpl);
                    let title = serde_json::to_value(&tpl)
                        .ok()
                        .and_then(|v| v.get("title").and_then(|t| t.as_str()).map(|s| s.to_string()))
                        .or_else(|| prev_title.filter(|t| !t.trim().is_empty()))
                        .unwrap_or_else(|| "Nội dung cập nhật".into());
                    ctx.tx
                        .execute(
                            "INSERT INTO content_revisions
                             (id, entity_id, base_revision_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, source_ref_ids_json, created_at)
                             VALUES (?1, ?2, ?3, 'source', 'semantic', ?4, ?5, ?6, ?6, COALESCE((SELECT source_ref_ids_json FROM content_revisions WHERE id = ?3), '[]'), ?7)",
                            params![&new_rev, eid, &cur_rev, &title, &p_json, &s_hash, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.tx.execute(
                        "INSERT OR IGNORE INTO content_dependencies (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                         SELECT ?1, target_entity_id, target_revision_id, dep_kind
                         FROM content_dependencies
                         WHERE owner_revision_id = ?2 AND dep_kind != 'linked_item'
                           AND (NOT ?3 OR dep_kind != 'ku')",
                        params![&new_rev, &cur_rev, proposal_kus.is_some()],
                    ).map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    for ku in proposal_kus.into_iter().flatten() {
                        ctx.tx.execute(
                            "INSERT INTO content_dependencies (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
                             SELECT ?1, id, current_revision_id, 'ku' FROM entities WHERE id = ?2",
                            params![&new_rev, ku],
                        ).map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    }
                    let stale_dependency = || DomainError::conflict(
                        "STALE_PROPOSAL", "Nội dung liên kết đã thay đổi. Hãy tổng hợp lại để nhận đề xuất mới.", None,
                    );
                    sync_linked_item_dependencies(&ctx.tx, &topic_id, eid, &new_rev, &tpl)
                        .map_err(|error| match error.code.as_str() {
                            "CONTENT_NOT_FOUND" | "INVALID_INPUT" | "LEARNING_GATE_LOCKED" => stale_dependency(),
                            _ => error,
                        })?;
                    if !issue_dependencies_valid(&ctx.tx, &topic_id, eid, Some(&new_rev))? {
                        return Err(stale_dependency());
                    }
                    let published_status = if has_open_blocking_issues(&ctx.tx,eid,Some(issue_id))? {"suspended"} else {"valid"};
                    ctx.tx
                        .execute(
                            "UPDATE entities SET template_id = ?1, current_revision_id = ?2, recall_revision_id = ?2, status = ?5, updated_at = ?3 WHERE id = ?4",
                            params![tpl.template_id(), &new_rev, now, eid, published_status],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    let _ = ctx.tx.execute("DELETE FROM content_drafts WHERE entity_id = ?1", [eid]);
                    upsert_entity_search_fts(&ctx.tx, &topic_id, eid, &kind, &title, tpl.template_id())?;
                    if kind == "flashcard" {
                        let _ = ctx.tx.execute("DELETE FROM flashcard_schedules WHERE card_id = ?1", [eid]);
                        ctx.emit_event("learning.schedule_changed", json!({ "card_ids": [eid], "topic_ids": [&topic_id] }));
                    } else if kind == "slide" {
                        if let Some(ref lesson_id) = parent_id {
                            let _ = ctx.tx.execute("DELETE FROM lesson_progress WHERE lesson_id = ?1", [lesson_id]);
                        }
                    }
                    if kind == "summary" {
                        ctx.tx.execute("UPDATE chapter_progress SET summary_completed_at=NULL,summary_revision_id=NULL WHERE chapter_id=?1",[&parent_id])
                            .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                    }
                    crate::app_services::learning_service::invalidate_entity_in_sessions(ctx, eid, now)?;
                    ctx.emit_event("knowledge.changed", json!({ "topic_ids": [&topic_id], "entity_ids": [eid], "subtype": "proposal_applied" }));
                }

                ctx.tx
                    .execute("UPDATE review_issues SET state = ?1, updated_at = ?2 WHERE id = ?3", params![next_state, now, issue_id])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                if let Some(eid) = target_eid {
                    let blocking = has_open_blocking_issues(&ctx.tx,&eid,None)?;
                    let target: Option<(String,Option<String>)> = ctx.tx.query_row(
                        "SELECT e.kind,cr.payload_json FROM entities e LEFT JOIN content_revisions cr ON cr.id=e.current_revision_id
                         WHERE e.id=?1 AND e.topic_id=?2 AND e.deleted_at IS NULL", params![&eid, &topic_id], |r|Ok((r.get(0)?,r.get(1)?))).optional()
                        .map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
                    let valid = target.is_some_and(|(kind,payload)| {
                        let legacy_chapter = kind == "chapter" && issue_kind == "lesson"
                            && matches!(action,"resolve"|"dismiss")
                            && matches!(issue_reason.as_str(),"incorrect"|"bad-answer"|"knowledge_wrong"|"answer_wrong");
                        let valid_ku = kind == "ku" && payload.as_deref().and_then(|s|serde_json::from_str::<Value>(s).ok())
                            .and_then(|v|v.get("statement").and_then(Value::as_str).map(|s|!s.trim().is_empty())).unwrap_or(false);
                        legacy_chapter || valid_ku || payload.and_then(|s|serde_json::from_str::<TemplatePayload>(&s).ok())
                            .is_some_and(|p|validate_template_payload(&p).valid)
                    });
                    let caused_by_issue: bool = ctx.tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM review_issues WHERE target_entity_id=?1
                         AND reason_code IN ('incorrect','bad-answer','knowledge_wrong','answer_wrong'))", [&eid], |r|r.get(0))
                        .map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?;
                    if blocking {
                        ctx.tx.execute("UPDATE entities SET status='suspended',updated_at=?1 WHERE id=?2 AND topic_id=?3 AND status='valid'",params![now,&eid,&topic_id])
                            .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                    } else if valid && caused_by_issue && issue_dependencies_valid(&ctx.tx, &topic_id, &eid, None)? {
                        ctx.tx.execute("UPDATE entities SET status='valid',updated_at=?1 WHERE id=?2 AND topic_id=?3 AND status='suspended' AND deleted_at IS NULL",params![now,&eid,&topic_id])
                            .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
                    }
                    recover_issue_dependents(ctx, &topic_id, &[eid.clone()], now)?;
                    ctx.emit_event("knowledge.changed",json!({"topic_ids":[&topic_id],"entity_ids":[&eid]}));
                    ctx.emit_event("learning.schedule_changed",json!({"topic_ids":[&topic_id],"card_ids":[&eid]}));
                }
                ctx.emit_event("review_issues.changed", json!({ "topic_id": topic_id, "issue_id": issue_id, "state": next_state }));
                Ok(true)
            },
        )?;
        Ok((done, events))
    }

    pub fn create_practice_entity(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        parent_id: Option<&str>,
        title: &str,
        payload: &TemplatePayload,
    ) -> Result<(EntityNodeProjection, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        validate_template_payload(payload).into_domain_error()?;
        let kind = payload.expected_entity_kind().as_str().to_string();
        if !matches!(kind.as_str(), "slide" | "flashcard" | "question" | "game_content") {
            return Err(DomainError::invalid_input(
                "payload",
                "Chỉ hỗ trợ tạo mới Slide, Flashcard, Q&A hoặc Mini Game qua lệnh này.",
            ));
        }
        let clean_title = if title.trim().is_empty() {
            "Mục mới".to_string()
        } else {
            title.trim().to_string()
        };

        let (_, proj, events) = self.boot.db.with_write(
            request_id,
            generation,
            "create_practice_entity",
            &json!({ "topic_id": topic_id, "parent_id": parent_id, "kind": &kind, "title": &clean_title, "payload": payload }),
            |ctx| {
                let topic_exists: bool = ctx
                    .tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM topics WHERE id = ?1 AND deleted_at IS NULL)",
                        [topic_id],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                    == 1;
                if !topic_exists {
                    return Err(DomainError::not_found("TOPIC_NOT_FOUND", "Không tìm thấy chủ đề."));
                }
                let target_parent: Option<String> = if let Some(pid) = parent_id {
                    let parent_kind: Option<String> = ctx
                        .tx
                        .query_row(
                            "SELECT kind FROM entities WHERE id = ?1 AND topic_id = ?2 AND deleted_at IS NULL",
                            params![pid, topic_id],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let Some(pkind) = parent_kind else {
                        return Err(DomainError::not_found("CONTENT_NOT_FOUND", "Chương hoặc bài học đích không tồn tại trong chủ đề."));
                    };
                    if kind == "slide" && pkind != "lesson" {
                        return Err(DomainError::invalid_input("parent_id", "Slide mới phải thuộc một bài học hợp lệ."));
                    }
                    if kind != "slide" && pkind != "chapter" && pkind != "lesson" {
                        return Err(DomainError::invalid_input("parent_id", "Mục luyện tập phải thuộc một chương hoặc bài học hợp lệ."));
                    }
                    Some(pid.to_string())
                } else if kind == "slide" {
                    let first_lesson: Option<String> = ctx
                        .tx
                        .query_row(
                            "SELECT id FROM entities WHERE topic_id = ?1 AND kind = 'lesson' AND deleted_at IS NULL ORDER BY sort_order ASC LIMIT 1",
                            [topic_id],
                            |r| r.get(0),
                        )
                        .optional()
                        .ok()
                        .flatten();
                    if first_lesson.is_none() {
                        return Err(DomainError::not_found("CONTENT_NOT_FOUND", "Chủ đề chưa có bài học để thêm slide."));
                    }
                    first_lesson
                } else {
                    let first_chapter: Option<String> = ctx
                        .tx
                        .query_row(
                            "SELECT id FROM entities WHERE topic_id = ?1 AND kind = 'chapter' AND deleted_at IS NULL ORDER BY sort_order ASC LIMIT 1",
                            [topic_id],
                            |r| r.get(0),
                        )
                        .optional()
                        .ok()
                        .flatten();
                    if first_chapter.is_none() {
                        let _ = ctx.tx.execute(
                            "UPDATE topics SET kind = ?1 WHERE id = ?2 AND kind = 'structured'",
                            params![TopicKind::StandalonePractice.as_str(), topic_id],
                        );
                    }
                    first_chapter
                };
                let max_ord: i64 = ctx
                    .tx
                    .query_row("SELECT COALESCE(MAX(sort_order), 0) FROM entities WHERE topic_id = ?1 AND kind = ?2", params![topic_id, &kind], |r| r.get(0))
                    .unwrap_or(0);
                let eid = Uuid::new_v4().to_string();
                let rev_id = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
                let p_json = serde_json::to_string(payload).unwrap();
                let s_hash = compute_semantic_hash(payload);
                ctx.tx
                    .execute(
                        "INSERT INTO entities
                         (id, topic_id, parent_id, kind, template_id, sort_order, current_revision_id, recall_revision_id, status, origin, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 'valid', 'user', ?8, ?8)",
                        params![&eid, topic_id, target_parent, &kind, payload.template_id(), max_ord + 1, &rev_id, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.tx
                    .execute(
                        "INSERT INTO content_revisions
                         (id, entity_id, origin, revision_class, title, payload_json, payload_hash, semantic_hash, created_at)
                         VALUES (?1, ?2, 'user', 'semantic', ?3, ?4, ?5, ?5, ?6)",
                        params![&rev_id, &eid, &clean_title, &p_json, &s_hash, now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                // Adding a new slide to a completed lesson invalidates RULE-SEEN progress (M-22)
                if kind == "slide" {
                    if let Some(ref lesson_id) = target_parent {
                        let _ = ctx.tx.execute("DELETE FROM lesson_progress WHERE lesson_id = ?1", [lesson_id]);
                    }
                }
                // Validate and record linked_item dependency for G-T03 (question_ref) / G-T04 (cloze_ref) (H-11)
                sync_linked_item_dependencies(&ctx.tx, topic_id, &eid, &rev_id, payload)?;
                upsert_entity_search_fts(&ctx.tx, topic_id, &eid, &kind, &clean_title, payload.template_id())?;
                ctx.emit_event("knowledge.changed", json!({ "topic_ids": [topic_id], "entity_ids": [&eid], "subtype": "entity_created" }));
                Ok(EntityNodeProjection {
                    system_title: None,
                practice_eligible: None,
                    id: eid,
                    parent_id: target_parent,
                    kind: kind.clone(),
                    template_id: Some(payload.template_id().to_string()),
                    sort_order: max_ord + 1,
                    current_revision_id: Some(rev_id),
                    status: "valid".into(),
                    title: clean_title.clone(),
                    payload: serde_json::to_value(payload).unwrap(),
                    completed: false,
                })
            },
        )?;
        Ok((proj, events))
    }

    /// Stage a read-only copy of an imported source blob under `cache_dir/open_external/` with its safe filename for macOS Preview.
    pub fn prepare_external_source_file(
        &self,
        generation: Option<&str>,
        source_version_id: &str,
    ) -> Result<String, DomainError> {
        let (_, ((filename, format, sha_opt), pinned)) = self.boot.db.with_read(generation, |conn, _| {
            conn.query_row(
                "SELECT filename, format, blob_sha256 FROM document_versions WHERE id = ?1",
                [source_version_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)),
            )
            .optional()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
            .ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Không tìm thấy tài liệu nguồn."))
                .and_then(|row| { let pinned = pin_source_for_read(&self.boot,row.2.as_deref())?; Ok((row,pinned)) })
        })?;
        let sha = sha_opt.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Bản lưu nguồn không còn tồn tại."))?;
        let pinned = pinned.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND","Bản lưu nguồn không còn tồn tại."))?;
        let blob_path = pinned.path();
        #[cfg(test)] tests::source_io_checkpoint();
        let expected_ext = match format.as_str() {
            "pdf" => "pdf",
            "docx" => "docx",
            "markdown" => "md",
            "json" => "json",
            _ => "txt",
        };
        let raw_stem = Path::new(&filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("source_document");
        let safe_stem: String = raw_stem
            .chars()
            .map(|c| if c == '/' || c == '\\' || c == '\0' || c == ':' { '_' } else { c })
            .collect();
        let safe_name = format!("{safe_stem}.{expected_ext}");
        let ext_dir = self.boot.cache_dir.join("open_external");
        fs::create_dir_all(&ext_dir).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        let dst = ext_dir.join(format!("{}-{}", &sha[..8], safe_name));
        fs::copy(&blob_path, &dst).map_err(|e| DomainError::new("STORAGE_UNAVAILABLE", e.to_string(), true))?;
        Ok(dst.to_string_lossy().to_string())
    }

    /// Copy the original source blob to a user-chosen destination path (POP-07-source export-orig).
    pub fn export_original_source(
        &self,
        generation: Option<&str>,
        source_version_id: &str,
        dest_path: &Path,
    ) -> Result<bool, DomainError> {
        self.boot.ensure_outside_app_dirs(
            dest_path,
            "Không thể xuất tệp nguồn vào bên trong thư mục dữ liệu ứng dụng.",
        ).map_err(|mut error| { error.code = "EXPORT_PATH_FORBIDDEN".into(); error })?;
        let (_, (sha_opt, pinned)) = self.boot.db.with_read(generation, |conn, _| {
            conn.query_row(
                "SELECT blob_sha256 FROM document_versions WHERE id = ?1",
                [source_version_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
            .ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Không tìm thấy tài liệu nguồn."))
                .and_then(|row| { let pinned = pin_source_for_read(&self.boot,row.as_deref())?; Ok((row,pinned)) })
        })?;
        let _sha = sha_opt.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Bản lưu nguồn không còn tồn tại."))?;
        let pinned = pinned.ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND","Bản lưu nguồn không còn tồn tại."))?;
        let blob_path = pinned.path();
        #[cfg(test)] tests::source_io_checkpoint();
        if let Some(parent) = dest_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::copy(&blob_path, dest_path).map_err(|e| DomainError::new("EXPORT_FAILED", e.to_string(), true))?;
        Ok(true)
    }

    /// Global / Library FTS5 search with Vietnamese accent folding (`đ→d`) and literal quoting.
    /// NEVER leaks locked/hidden answers because `search_fts` only indexes safe metadata (DSH-T17).
    pub fn search(&self, generation: Option<&str>, query: &str, limit: usize) -> Result<Vec<SearchHitProjection>, DomainError> {
        if normalize_search_key(query).is_empty() { return Ok(Vec::new()); }
        Ok(self.search_page_internal(generation, query, limit, None, true)?.1.items)
    }

    pub fn search_versioned(&self,generation:Option<&str>,query:&str,limit:usize)->Result<(DbMeta,Vec<SearchHitProjection>),DomainError>{
        if normalize_search_key(query).is_empty(){return self.boot.db.with_read(generation,|_,_|Ok(Vec::new()));}
        self.search_page_internal(generation,query,limit,None,true).map(|(meta,page)|(meta,page.items))
    }

    pub fn search_page(&self, generation: Option<&str>, query: &str, limit: usize, cursor: Option<&SearchCursor>)
        -> Result<(crate::infra::db::DbMeta, SearchPageProjection), DomainError> {
        self.search_page_internal(generation,query,limit,cursor,false)
    }

    fn search_page_internal(&self, generation: Option<&str>, query: &str, limit: usize, cursor: Option<&SearchCursor>, legacy_subtitle: bool)
        -> Result<(crate::infra::db::DbMeta, SearchPageProjection), DomainError> {
        let normalized = normalize_search_key(query);
        let terms: Vec<_> = normalized.split_whitespace().map(|term|
            term.chars().filter(|c| *c != '"' && !c.is_control()).collect::<String>())
            .filter(|term| !term.is_empty()).collect();
        let query_key = terms.join(" ");
        let expression = terms.iter().map(|term| format!("\"{term}\"*")).collect::<Vec<_>>().join(" ");
        let limit = limit.clamp(1, 50);
        self.boot.db.with_read(generation, |conn, meta| {
            let offset = match cursor {
                Some(cursor) if cursor.query_key == query_key && cursor.generation_id == meta.generation_id
                    && cursor.data_revision == meta.data_revision && cursor.offset <= 9_007_199_254_740_991 - limit as u64 => cursor.offset,
                Some(_) => return Err(DomainError::new("SEARCH_CURSOR_STALE", "Search changed; reload the first page.", true)),
                None => 0,
            };
            if expression.is_empty() {
                if cursor.is_some() { return Err(DomainError::new("SEARCH_CURSOR_STALE","Recent results do not accept a cursor.",true)); }
                if !normalized.is_empty() { return Ok(SearchPageProjection { items: Vec::new(), next_cursor: None }); }
                let mut statement = conn.prepare("SELECT t.id,t.title FROM topic_access a JOIN topics t ON t.id=a.topic_id
                    WHERE t.deleted_at IS NULL ORDER BY a.last_access_at DESC,a.interaction_seq DESC,t.id ASC LIMIT 5")
                    .map_err(|e| DomainError::new("SEARCH_FAILED", e.to_string(), true))?;
                let items = statement.query_map([], |r| Ok(SearchHitProjection {
                    entity_id:r.get(0)?,topic_id:r.get(0)?,group_kind:"topic".into(),title:r.get(1)?,subtitle:String::new(),
                    entity_kind:Some("topic".into()),template_id:None,breadcrumb:Vec::new(),snippet:None,system_title:None,
                })).map_err(|e| DomainError::new("SEARCH_FAILED", e.to_string(), true))?
                    .collect::<Result<Vec<_>,_>>().map_err(|e| DomainError::new("SEARCH_FAILED",e.to_string(),true))?;
                return Ok(SearchPageProjection { items, next_cursor: None });
            }
            let sql = "SELECT search_fts.entity_id,search_fts.topic_id,search_fts.group_kind,search_fts.title_raw,
                t.title,e.kind,e.template_id,COALESCE(pc.title,''),COALESCE(gc.title,''),
                e.origin='source' AND cr.title=search_fts.title_raw
                  AND EXISTS(SELECT 1 FROM content_revisions root WHERE root.entity_id=e.id AND root.base_revision_id IS NULL AND root.origin='source' AND root.title=cr.title)
                  AND NOT EXISTS(SELECT 1 FROM content_revisions history WHERE history.entity_id=e.id AND (history.title!=cr.title OR history.origin='imported')), search_fts.subtitle_raw
                FROM search_fts JOIN topics t ON t.id=search_fts.topic_id AND t.deleted_at IS NULL
                LEFT JOIN entities e ON e.id=search_fts.entity_id AND e.topic_id=t.id AND e.deleted_at IS NULL
                LEFT JOIN content_revisions cr ON cr.id=e.current_revision_id
                LEFT JOIN entities parent ON parent.id=e.parent_id AND parent.deleted_at IS NULL
                LEFT JOIN content_revisions pc ON pc.id=parent.current_revision_id
                LEFT JOIN entities grand ON grand.id=parent.parent_id AND grand.deleted_at IS NULL
                LEFT JOIN content_revisions gc ON gc.id=grand.current_revision_id
                WHERE search_fts MATCH ?1 AND (
                  (search_fts.group_kind='topic' AND search_fts.entity_id=t.id)
                  OR (search_fts.group_kind='source' AND EXISTS(SELECT 1 FROM topic_documents td WHERE td.topic_id=t.id AND td.source_version_id=search_fts.entity_id AND td.detached_at IS NULL))
                  OR (search_fts.group_kind IN ('lesson','practice') AND e.id IS NOT NULL))
                ORDER BY bm25(search_fts) ASC,search_fts.entity_id ASC,search_fts.topic_id ASC,search_fts.group_kind ASC LIMIT ?2 OFFSET ?3";
            let mut statement = conn.prepare(sql).map_err(|e| DomainError::new("SEARCH_FAILED",e.to_string(),true))?;
            let mut items = statement.query_map(params![expression,limit as i64 + 1,offset as i64], |r| {
                let title: String = r.get(3)?;
                let template_id: Option<String> = r.get(6)?;
                let mut breadcrumb = vec![r.get::<_, String>(4)?];
                for index in [8,7] { let label: String=r.get(index)?;if !label.is_empty(){breadcrumb.push(label);} }
                let subtitle=if legacy_subtitle { r.get::<_,String>(10)? } else { breadcrumb.join(" · ") };
                Ok(SearchHitProjection { entity_id:r.get(0)?,topic_id:r.get(1)?,group_kind:r.get(2)?,
                    entity_kind:r.get(5)?,system_title:system_title_label(&title,template_id.as_deref(),r.get::<_,Option<bool>>(9)?.unwrap_or(false)),
                    template_id,breadcrumb,snippet:Some(search_snippet(format!("{title} — {subtitle}"),&query_key)),title,subtitle })
            }).map_err(|e| DomainError::new("SEARCH_FAILED",e.to_string(),true))?
                .collect::<Result<Vec<_>,_>>().map_err(|e| DomainError::new("SEARCH_FAILED",e.to_string(),true))?;
            let has_more=items.len()>limit;
            items.truncate(limit);
            let next_cursor=has_more.then(||SearchCursor { query_key:query_key.clone(),generation_id:meta.generation_id.clone(),data_revision:meta.data_revision,offset:offset+items.len() as u64 });
            Ok(SearchPageProjection { items, next_cursor })
        })
    }

    /// Render a source document page for `UI-009 Source Viewer` (native PNG for PDF; text for DOCX/MD/TXT).
    pub fn render_source_page(
        &self,
        generation: Option<&str>,
        source_version_id: &str,
        page: u32,
        scale_percent: f64,
        password: Option<&str>,
    ) -> Result<SourcePageRender, DomainError> {
        let (_, ((filename, format, blob_sha_opt, page_count, is_missing), pinned)) =
            self.boot.db.with_read(generation, |conn, _| {
                conn.query_row(
                    "SELECT filename, format, blob_sha256, COALESCE(page_count, 1), is_missing
                     FROM document_versions WHERE id = ?1",
                    [source_version_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, i64>(3)?,
                            r.get::<_, i64>(4)? == 1,
                        ))
                    },
                )
                .optional()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .ok_or_else(|| DomainError::not_found("SOURCE_NOT_FOUND", "Không tìm thấy tài liệu nguồn."))
                .and_then(|row| { let pinned = pin_source_for_read(&self.boot,row.2.as_deref())?; Ok((row,pinned)) })
            })?;

        if is_missing {
            return Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: page.max(1),
                total_pages: page_count.max(1) as u32,
                is_missing: true,
                image_data_url: None,
                text_content: None,
            });
        }

        let Some(_sha) = blob_sha_opt else {
            return Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: page.max(1),
                total_pages: page_count.max(1) as u32,
                is_missing: true,
                image_data_url: None,
                text_content: None,
            });
        };

        let Some(pinned) = pinned else {
            return Ok(SourcePageRender {
                source_version_id:source_version_id.to_string(),filename,format,page:page.max(1),
                total_pages:page_count.max(1) as u32,is_missing:true,image_data_url:None,text_content:None,
            });
        };
        let blob_path = pinned.path();

        #[cfg(test)] tests::source_io_checkpoint();
        if format == "pdf" && !is_missing {
            let safe_page = page.clamp(1, page_count.max(1) as u32);
            let safe_scale = if scale_percent.is_finite() && scale_percent > 0.0 {
                scale_percent.clamp(25.0, 400.0)
            } else {
                100.0
            };
            let png = render_pdf_page_png(&blob_path, password, safe_page, safe_scale)?;
            let text = extract_pdf_page_text(&blob_path,password,safe_page)?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
            Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: safe_page,
                total_pages: page_count.max(1) as u32,
                is_missing: false,
                image_data_url: Some(format!("data:image/png;base64,{b64}")),
                text_content: Some(text),
            })
        } else if format == "docx" && !is_missing {
            let extracted = docx::extract_docx(&blob_path, &filename)
                .map_err(|e| DomainError::new("SOURCE_RENDER_FAILED", e.message_key, false))?;
            let mut parts = Vec::new();
            for block in extracted.blocks {
                if block.table_columns.is_empty() && block.table_rows.is_empty() && !block.raw_text.trim().is_empty() {
                    parts.push(block.raw_text);
                }
                if !block.table_columns.is_empty() {
                    parts.push(block.table_columns.join(" | "));
                }
                for row in block.table_rows {
                    parts.push(row.join(" | "));
                }
            }
            Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: 1,
                total_pages: 1,
                is_missing: false,
                image_data_url: None,
                text_content: Some(parts.join("\n\n")),
            })
        } else {
            let text_body = if format == "text" {
                crate::infra::extractors::text::read_text_for_view(&blob_path)
                    .map_err(|e| DomainError::new("SOURCE_RENDER_FAILED", e.message_key, e.retryable))?
            } else {
                const MAX_VIEW_BYTES: u64 = 64 * 1024 * 1024;
                let file = fs::File::open(&blob_path).map_err(|e| DomainError::new("SOURCE_RENDER_FAILED", e.to_string(), true))?;
                let mut raw_bytes = Vec::new();
                file.take(MAX_VIEW_BYTES + 1).read_to_end(&mut raw_bytes)
                    .map_err(|e| DomainError::new("SOURCE_RENDER_FAILED", e.to_string(), true))?;
                if raw_bytes.len() as u64 > MAX_VIEW_BYTES {
                    return Err(DomainError::new("SOURCE_RENDER_FAILED", "Tệp văn bản vượt quá giới hạn 64 MiB.", false));
                }
                String::from_utf8_lossy(&raw_bytes).into_owned()
            };
            Ok(SourcePageRender {
                source_version_id: source_version_id.to_string(),
                filename,
                format,
                page: 1,
                total_pages: 1,
                is_missing: false,
                image_data_url: None,
                text_content: Some(text_body),
            })
        }
    }

    /// Export selected topics to a clean `KnowledgePackageV1` JSON file (no FSRS, history, or raw binary blobs).
    pub fn export_knowledge_json(
        &self,
        generation: Option<&str>,
        topic_ids: &[Id],
        dest_path: &Path,
    ) -> Result<usize, DomainError> {
        self.boot.ensure_outside_app_dirs(
            dest_path,
            "Không thể xuất tệp kiến thức vào bên trong thư mục dữ liệu ứng dụng.",
        ).map_err(|mut error| { error.code = "EXPORT_PATH_FORBIDDEN".into(); error })?;
        let (_, pkg) = self.boot.db.with_read(generation, |conn, _| {
            let mut pkg_topics = Vec::new();
            for tid in topic_ids {
                let proj = load_topic_projection(conn, tid)?;
                let mut sources: Vec<PackageSourceMeta> = Vec::new();
                let mut seen_source_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
                for s in &proj.sources {
                    let meta_row: Option<(Option<String>, Option<i64>, i64, String)> = conn
                        .query_row(
                            "SELECT blob_sha256, page_count, is_missing, metadata_json FROM document_versions WHERE id = ?1",
                            [&s.id],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                        )
                        .optional()
                        .map_err(|err| DomainError::new("READ_FAILED", err.to_string(), true))?;
                    let (sha256, page_count, is_missing, metadata_json) =
                        meta_row.unwrap_or((None, None, if s.is_missing { 1 } else { 0 }, "{}".into()));
                    seen_source_ids.insert(s.id.clone());
                    sources.push(PackageSourceMeta {
                        id: s.id.clone(),
                        filename: s.filename.clone(),
                        format: s.format.clone(),
                        sha256,
                        byte_length: s.byte_length.max(0) as u64,
                        page_count,
                        is_missing: is_missing != 0,
                        metadata_json,
                        linked_in_library: true,
                    });
                }

                let mut source_refs: Vec<PackageSourceRef> = Vec::new();
                let mut seen_ref_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
                let mut entities = Vec::with_capacity(proj.entities.len());
                for e in &proj.entities {
                    let mut dependency_ids: Vec<Id> = Vec::new();
                    let mut source_version_ids: Vec<Id> = Vec::new();
                    let mut source_ref_ids: Vec<Id> = Vec::new();
                    if let Some(rev_id) = &e.current_revision_id {
                        let mut dep_stmt = conn
                            .prepare(
                                "SELECT DISTINCT target_entity_id FROM content_dependencies
                                 WHERE owner_revision_id = ?1",
                            )
                            .map_err(|err| DomainError::new("READ_FAILED", err.to_string(), true))?;
                        dependency_ids = dep_stmt
                            .query_map([rev_id], |r| r.get(0))
                            .map_err(|err| DomainError::new("READ_FAILED", err.to_string(), true))?
                            .filter_map(Result::ok)
                            .collect();
                        drop(dep_stmt);

                        let ref_ids_json: String = conn
                            .query_row(
                                "SELECT source_ref_ids_json FROM content_revisions WHERE id = ?1",
                                [rev_id],
                                |r| r.get(0),
                            )
                            .unwrap_or_else(|_| "[]".into());
                        let ref_ids: Vec<String> = serde_json::from_str(&ref_ids_json).unwrap_or_default();
                        for ref_id in ref_ids {
                            let ref_row: Option<(String, String, Option<String>, String, Option<String>)> = conn
                                .query_row(
                                    "SELECT source_version_id, locator_json, quote, availability, reason
                                     FROM source_references WHERE id = ?1",
                                    [&ref_id],
                                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                                )
                                .optional()
                                .map_err(|err| DomainError::new("READ_FAILED", err.to_string(), true))?;
                            if let Some((sv, locator_json, quote, availability, reason)) = ref_row {
                                source_ref_ids.push(ref_id.clone());
                                if !source_version_ids.contains(&sv) {
                                    source_version_ids.push(sv.clone());
                                }
                                if seen_ref_ids.insert(ref_id.clone()) {
                                    source_refs.push(PackageSourceRef {
                                        id: ref_id,
                                        source_version_id: sv.clone(),
                                        locator_json,
                                        quote,
                                        availability,
                                        reason,
                                    });
                                }
                                if !seen_source_ids.contains(&sv) {
                                    if let Some(dv) = conn
                                        .query_row(
                                            "SELECT filename, format, blob_sha256, byte_length, page_count, is_missing, metadata_json
                                             FROM document_versions WHERE id = ?1",
                                            [&sv],
                                            |r| {
                                                Ok((
                                                    r.get::<_, String>(0)?,
                                                    r.get::<_, String>(1)?,
                                                    r.get::<_, Option<String>>(2)?,
                                                    r.get::<_, i64>(3)?,
                                                    r.get::<_, Option<i64>>(4)?,
                                                    r.get::<_, i64>(5)?,
                                                    r.get::<_, String>(6)?,
                                                ))
                                            },
                                        )
                                        .optional()
                                        .map_err(|err| DomainError::new("READ_FAILED", err.to_string(), true))?
                                    {
                                        seen_source_ids.insert(sv.clone());
                                        sources.push(PackageSourceMeta {
                                            id: sv,
                                            filename: dv.0,
                                            format: dv.1,
                                            sha256: dv.2,
                                            byte_length: dv.3.max(0) as u64,
                                            page_count: dv.4,
                                            is_missing: dv.5 != 0,
                                            metadata_json: dv.6,
                                            linked_in_library: false,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    entities.push(PackageNode {
                        id: e.id.clone(),
                        parent_id: e.parent_id.clone(),
                        kind: e.kind.clone(),
                        sort_order: e.sort_order,
                        title: if e.kind == "ku" { e.payload.get("statement").and_then(Value::as_str).unwrap_or("").to_string() } else { e.title.clone() },
                        status: e.status.clone(),
                        payload: serde_json::from_value::<TemplatePayload>(e.payload.clone()).ok(),
                        dependency_ids,
                        source_version_ids,
                        source_ref_ids,
                    });
                }

                pkg_topics.push(PackageTopic {
                    id: proj.id,
                    title: proj.title,
                    description: proj.description,
                    folder_name: Some(proj.folder_name),
                    kind: TopicKind::from_str(&proj.kind).unwrap_or(TopicKind::Structured),
                    sources,
                    source_refs,
                    entities,
                });
            }
            Ok(KnowledgePackageV1 {
                package_type: "knowledge".into(),
                schema_version: KNOWLEDGE_PACKAGE_SCHEMA_VERSION,
                exported_at: Utc::now().to_rfc3339(),
                topics: pkg_topics,
            })
        })?;

        let serialized = serde_json::to_vec_pretty(&pkg)
            .map_err(|e| DomainError::new("EXPORT_FAILED", e.to_string(), false))?;
        let tmp = dest_path.with_extension(format!("json.{}.tmp",Uuid::new_v4()));
        let result=(|| {
            use std::io::Write;
            let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            file.write_all(&serialized)?;file.sync_all()?;drop(file);
            fs::rename(&tmp,dest_path)
        })();
        if let Err(error)=result {let _=fs::remove_file(&tmp);return Err(DomainError::new("EXPORT_FAILED",error.to_string(),true));}
        Ok(pkg.topics.len())
    }
}

pub(crate) fn redact_locked_topic_practice(
    conn: &rusqlite::Connection,
    proj: &mut TopicProjection,
) -> Result<(), DomainError> {
    let mut gate_cache = crate::app_services::learning_service::GateEvalCache::default();
    crate::app_services::learning_service::prime_topic_gate_cache(conn,proj,&mut gate_cache)?;
    redact_locked_topic_practice_cached(conn, proj, &mut gate_cache)
}

fn redact_locked_topic_practice_cached(
    conn: &rusqlite::Connection,
    proj: &mut TopicProjection,
    gate_cache: &mut crate::app_services::learning_service::GateEvalCache,
) -> Result<(), DomainError> {
    project_topic_practice_cached(conn, proj, gate_cache, true)
}

fn project_topic_practice_cached(
    conn: &rusqlite::Connection,
    proj: &mut TopicProjection,
    gate_cache: &mut crate::app_services::learning_service::GateEvalCache,
    redact_answers: bool,
) -> Result<(), DomainError> {
    for ent in &mut proj.entities {
        if matches!(ent.kind.as_str(), "flashcard" | "question" | "game_content") {
            let eligible = matches!(
                crate::app_services::learning_service::evaluate_entity_gate_cached(
                    conn,
                    &ent.id,
                    gate_cache,
                )?,
                crate::domain::gate::GateDecision::Eligible
            );
            ent.practice_eligible = Some(eligible);
            if redact_answers && !eligible {
                if let Some(obj) = ent.payload.as_object_mut() {
                    for key in [
                        "answer",
                        "definition",
                        "mapping",
                        "ordered_steps",
                        "pairs",
                        "correct_id",
                        "correct",
                        "reference_answer",
                        "criteria",
                        "explanation",
                        "distinction",
                        "example",
                    ] {
                        obj.remove(key);
                    }
                    if let Some(Value::Array(blanks)) = obj.get_mut("blanks") {
                        for b in blanks {
                            if let Some(m) = b.as_object_mut() {
                                m.remove("answer");
                                m.remove("accepted_answers");
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn pin_source_for_read(boot: &AppBootstrap, sha: Option<&str>) -> Result<Option<crate::infra::blob_store::PinnedSourceBlob>,DomainError> {
    let Some(sha) = sha else { return Ok(None); };
    boot.blobs.read().map_err(|_|DomainError::new("INTERNAL_LOCK_ERROR","blob store lock poisoned",true))?.pin_source(sha)
}

fn upsert_entity_search_fts(
    tx: &rusqlite::Transaction<'_>, topic_id: &str, entity_id: &str,
    kind: &str, title: &str, subtitle: &str,
) -> Result<(), DomainError> {
    let group_kind = match kind {
        "lesson" => "lesson",
        "flashcard" | "question" | "game_content" => "practice",
        _ => return Ok(()),
    };
    let (payload, parent): (String, Option<String>) = tx.query_row(
        "SELECT cr.payload_json, parent.title FROM entities e
         JOIN content_revisions cr ON cr.id=e.current_revision_id
         LEFT JOIN entities p ON p.id=e.parent_id
         LEFT JOIN content_revisions parent ON parent.id=p.current_revision_id WHERE e.id=?1",
        [entity_id], |row| Ok((row.get(0)?,row.get(1)?)),
    ).map_err(|e| DomainError::new("READ_FAILED",e.to_string(),true))?;
    let payload = serde_json::from_str::<TemplatePayload>(&payload).ok();
    let safe_title = crate::infra::db::cloze_index_title(title,payload.as_ref(),parent.as_deref());
    tx.execute("DELETE FROM search_fts WHERE entity_id = ?1", [entity_id])
        .map_err(|e| DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
    tx.execute(
        "INSERT INTO search_fts (entity_id, topic_id, group_kind, title_raw, title_norm, subtitle_raw, body_norm)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, '')",
        params![entity_id,topic_id,group_kind,safe_title.as_ref(),normalize_search_key(&safe_title),subtitle],
    ).map_err(|e| DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
    Ok(())
}

fn remap_payload_entity_refs(raw: &str, id_map: &HashMap<String, String>) -> String {
    let Ok(mut value) = serde_json::from_str::<Value>(raw) else {
        return raw.to_string();
    };
    fn walk(value: &mut Value, id_map: &HashMap<String, String>) {
        match value {
            Value::String(s) => {
                if let Some(mapped) = id_map.get(s) {
                    *s = mapped.clone();
                }
            }
            Value::Array(items) => {
                for item in items {
                    walk(item, id_map);
                }
            }
            Value::Object(map) => {
                for item in map.values_mut() {
                    walk(item, id_map);
                }
            }
            _ => {}
        }
    }
    walk(&mut value, id_map);
    serde_json::to_string(&value).unwrap_or_else(|_| raw.to_string())
}

fn unique_topic_title_in_folder(
    conn: &Connection,
    folder_id: &str,
    base: &str,
    exclude_topic_id: Option<&str>,
) -> Result<String, DomainError> {
    for suffix in 0..100 {
        let cand = if suffix == 0 {
            base.to_string()
        } else {
            format!("{} ({})", base, suffix + 1)
        };
        let norm = normalize_entity_name(&cand);
        let dup: Option<String> = conn
            .query_row(
                "SELECT id FROM topics
                 WHERE folder_id = ?1 AND normalized_name = ?2 AND deleted_at IS NULL
                   AND (?3 IS NULL OR id != ?3)",
                params![folder_id, &norm, exclude_topic_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        if dup.is_none() {
            return Ok(cand);
        }
    }
    Ok(format!("{} ({})", base, &Uuid::new_v4().to_string()[..4]))
}

pub fn load_topic_projection(conn: &Connection, topic_id: &str) -> Result<TopicProjection, DomainError> {
    load_topic_projections(conn, &[topic_id.to_string()], None)?.into_iter().next()
        .ok_or_else(|| DomainError::not_found("TOPIC_NOT_FOUND", "Không tìm thấy chủ đề."))
}

fn load_topic_projections(conn: &Connection, topic_ids: &[String], detail_ids: Option<&[Id]>) -> Result<Vec<TopicProjection>, DomainError> {
    let ids = serde_json::to_string(topic_ids).map_err(|e| DomainError::new("READ_FAILED",e.to_string(),true))?;
    let detail_json = detail_ids.map(serde_json::to_string).transpose()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let mut header = conn.prepare(
            "SELECT t.id, t.folder_id, f.name, t.title, t.description, t.kind, t.metadata_rev,
                    (SELECT last_access_at FROM topic_access ta WHERE ta.topic_id = t.id)
             FROM topics t
             JOIN folders f ON f.id = t.folder_id
             JOIN json_each(?1) wanted ON wanted.value=t.id
             WHERE t.deleted_at IS NULL ORDER BY CAST(wanted.key AS INTEGER)")
        .map_err(|e| DomainError::new("READ_FAILED",e.to_string(),true))?;
    let rows = header.query_map([&ids],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                ))
            },
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .collect::<Result<Vec<_>,_>>().map_err(|e| DomainError::new("READ_FAILED",e.to_string(),true))?;

    let mut s_stmt = conn
        .prepare(
            "SELECT dv.id, dv.filename, dv.format, dv.byte_length, dv.page_count, dv.is_missing, td.topic_id,
                    dv.blob_sha256 IS NOT NULL
             FROM topic_documents td
             JOIN document_versions dv ON dv.id = td.source_version_id
             WHERE td.topic_id IN (SELECT value FROM json_each(?1)) AND td.detached_at IS NULL
             ORDER BY td.linked_at DESC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let source_rows: Vec<(String, SourceDocProjection, bool)> = s_stmt
        .query_map([&ids], |r| {
            Ok((r.get(6)?, SourceDocProjection {
                id: r.get(0)?,
                filename: r.get(1)?,
                format: r.get(2)?,
                byte_length: r.get(3)?,
                page_count: r.get(4)?,
                is_missing: r.get::<_, i64>(5)? == 1,
            }, r.get(7)?))
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let mut e_stmt = conn
        .prepare(
            "SELECT e.id, e.parent_id, e.kind, e.template_id, e.sort_order, e.current_revision_id, e.status,
                    COALESCE(cr.title, ''),
                    CASE WHEN e.kind='slide' AND ?2 IS NOT NULL
                              AND e.topic_id NOT IN (SELECT value FROM json_each(?2))
                         THEN '{}' ELSE COALESCE(cr.payload_json, '{}') END,
                    CASE
                      WHEN e.kind = 'summary' THEN 0
                      WHEN e.kind = 'slide' THEN EXISTS(
                        SELECT 1 FROM lesson_progress lp
                        JOIN entities parent_les ON parent_les.id = e.parent_id
                        WHERE lp.lesson_id = parent_les.id
                          AND lp.completed_revision_id = parent_les.current_revision_id
                      )
                      ELSE EXISTS(
                        SELECT 1 FROM lesson_progress lp
                        WHERE lp.lesson_id = e.id AND lp.completed_revision_id = e.current_revision_id
                      )
                    END, e.topic_id,
                    CASE WHEN e.kind IN ('flashcard','question','game_content') AND e.origin='source' THEN
                      EXISTS(SELECT 1 FROM content_revisions root WHERE root.entity_id=e.id AND root.base_revision_id IS NULL AND root.origin='source' AND root.title=cr.title)
                      AND NOT EXISTS(SELECT 1 FROM content_revisions history WHERE history.entity_id=e.id AND (history.title!=cr.title OR history.origin='imported'))
                    ELSE 0 END
             FROM entities e
             LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
             WHERE e.topic_id IN (SELECT value FROM json_each(?1)) AND e.deleted_at IS NULL
             ORDER BY e.sort_order ASC, e.id ASC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let mut entity_rows: Vec<(String, EntityNodeProjection)> = e_stmt
        .query_map(params![&ids, &detail_json], |r| {
            let p_str: String = r.get(8)?;
            let title: String = r.get(7)?;
            let template: Option<String> = r.get(3)?;
            Ok((r.get(10)?, EntityNodeProjection {
                system_title: system_title_label(&title, template.as_deref(), r.get(11)?),
                practice_eligible: None,
                id: r.get(0)?,
                parent_id: r.get(1)?,
                kind: r.get(2)?,
                template_id: r.get(3)?,
                sort_order: r.get(4)?,
                current_revision_id: r.get(5)?,
                status: r.get(6)?,
                title,
                payload: serde_json::from_str(&p_str).unwrap_or(json!({})),
                completed: r.get::<_, i64>(9)? == 1,
            }))
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let summary_chapters: Vec<_> = entity_rows.iter()
        .filter(|(_, entity)| entity.kind == "summary")
        .filter_map(|(_, entity)| entity.parent_id.as_deref())
        .collect();
    let completed_summaries = crate::app_services::learning_service::completed_summary_chapters(conn, &summary_chapters)?;
    for (_, entity) in &mut entity_rows {
        if entity.kind == "summary" {
            entity.completed = entity.parent_id.as_deref().is_some_and(|id| completed_summaries.contains(id));
        }
    }
    let available_sources: HashMap<_, _> = source_rows.iter()
        .filter(|(_, source, has_blob)| *has_blob && !source.is_missing)
        .map(|(topic, source, _)| ((topic.as_str(), source.id.as_str()), source))
        .collect();
    // Give the derived block ID TEXT affinity so SQLite can index the full lookup key.
    let mut i_stmt = conn
        .prepare(
            "WITH open_issues AS MATERIALIZED (
                 SELECT i.*,
                        CAST(CASE WHEN i.kind = 'source' AND i.old_payload_json IS NULL
                              AND (i.reason_code IN ('markdown_table_limit', 'unreadable_scan_page', 'docx_table_grid_inconsistent')
                                   OR i.reason_code GLOB 'low_ocr_confidence_*')
                              AND substr(i.title, 1, length(?2)) = ?2 AND substr(i.title, -1) = ')'
                             THEN substr(i.title, length(?2) + 1, length(i.title) - length(?2) - 1)
                        END AS TEXT) AS legacy_block_id
                 FROM review_issues i
                 WHERE i.topic_id IN (SELECT value FROM json_each(?1)) AND i.state = 'open'
             ), legacy_keys AS MATERIALIZED (
                 SELECT DISTINCT topic_id, legacy_block_id, reason_code
                 FROM open_issues WHERE legacy_block_id IS NOT NULL
             ), legacy_sources AS MATERIALIZED (
                 SELECT c.topic_id, c.block_id, c.reason, MIN(c.source_version_id) AS source_version_id
                 FROM coverage_ledger c
                 CROSS JOIN legacy_keys k
                   ON k.topic_id = c.topic_id AND k.legacy_block_id = c.block_id AND k.reason_code = c.reason
                 WHERE c.status = 'unresolved' AND c.topic_id IN (SELECT topic_id FROM legacy_keys)
                 GROUP BY c.topic_id, c.block_id, c.reason
                 HAVING COUNT(DISTINCT c.source_version_id) = 1
             )
             SELECT i.id, i.topic_id, i.target_entity_id, i.kind, i.reason_code, i.title, i.detail,
                    i.state, i.old_payload_json, i.proposed_payload_json, i.source_label, s.source_version_id
             FROM open_issues i
             LEFT JOIN legacy_sources s
               ON s.topic_id = i.topic_id AND s.block_id = i.legacy_block_id AND s.reason = i.reason_code
             ORDER BY i.created_at DESC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let issue_rows: Vec<(String, ReviewIssueProjection)> = i_stmt
        .query_map(params![ids, OCR_ISSUE_TITLE_PREFIX], |r| {
            let topic_id: String = r.get(1)?;
            let kind: String = r.get(3)?;
            let reason_code: String = r.get(4)?;
            let title: String = r.get(5)?;
            let old_s: Option<String> = r.get(8)?;
            let new_s: Option<String> = r.get(9)?;
            let source_context = if kind == "source" {
                review_issue_source_context(old_s.as_deref(), r.get(11)?, &title, &reason_code)
                    .and_then(|mut context| {
                        let key = (topic_id.as_str(), context.source_version_id.as_str());
                        let source = available_sources.get(&key)?;
                        let valid = match &context.locator {
                            Some(SourceLocator::PdfPage { page, .. }) => source.format == "pdf"
                                && source.page_count.is_none_or(|max| i64::from(*page) <= max),
                            // DOCX table offsets refer to the extracted block, not the ZIP bytes.
                            Some(SourceLocator::TextBlock { .. }) if source.format == "docx" =>
                                reason_code == "docx_table_grid_inconsistent",
                            Some(SourceLocator::TextBlock { end_byte, .. }) =>
                                matches!(source.format.as_str(), "markdown" | "text")
                                    && usize::try_from(source.byte_length).is_ok_and(|len| *end_byte <= len),
                            None => matches!(source.format.as_str(), "markdown" | "docx"),
                            _ => false,
                        };
                        if matches!(source.format.as_str(), "docx" | "text") {
                            context.format = Some(source.format.clone());
                        }
                        valid.then_some(context)
                    })
            } else {
                None
            };
            let old_val = old_s.filter(|_| kind != "source").and_then(|s| serde_json::from_str::<Value>(&s).ok());
            let new_val = new_s.and_then(|s| serde_json::from_str::<Value>(&s).ok());
            Ok((topic_id.clone(), ReviewIssueProjection {
                id: r.get(0)?,
                topic_id,
                target_entity_id: r.get(2)?,
                kind,
                reason_code,
                title,
                detail: r.get(6)?,
                state: r.get(7)?,
                old_text: old_val.as_ref().and_then(summarize_payload_preview),
                proposed_text: new_val.as_ref().and_then(summarize_payload_preview),
                old_payload: old_val,
                proposed_payload: new_val,
                source_label: r.get(10)?,
                source_context,
            }))
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let mut sources_by_topic: HashMap<String, Vec<SourceDocProjection>> = HashMap::new();
    let mut entities_by_topic: HashMap<String, Vec<EntityNodeProjection>> = HashMap::new();
    let mut issues_by_topic: HashMap<String, Vec<ReviewIssueProjection>> = HashMap::new();
    for (id, source, _) in source_rows { sources_by_topic.entry(id).or_default().push(source); }
    for (id, entity) in entity_rows { entities_by_topic.entry(id).or_default().push(entity); }
    for (id, issue) in issue_rows { issues_by_topic.entry(id).or_default().push(issue); }
    Ok(rows.into_iter().map(|row| {
    let sources = sources_by_topic.remove(&row.0).unwrap_or_default();
    let entities = entities_by_topic.remove(&row.0).unwrap_or_default();
    let issues = issues_by_topic.remove(&row.0).unwrap_or_default();
    let valid_lessons = entities
        .iter()
        .filter(|e| e.kind == "lesson" && e.status == "valid")
        .count() as i64;
    let completed_lessons = entities
        .iter()
        .filter(|e| e.kind == "lesson" && e.status == "valid" && e.completed)
        .count() as i64;
    let open_issue_count = issues.len() as i64;
    let readiness = if open_issue_count > 0 {
        "needs_review"
    } else if valid_lessons == 0 && row.5 == "structured" {
        "no_lessons"
    } else {
        "ready"
    };

    let catalogue_only = detail_ids.is_some_and(|ids| !ids.contains(&row.0));
    TopicProjection {
        id: row.0,
        catalogue_only,
        folder_id: row.1,
        folder_name: row.2,
        title: row.3,
        description: row.4,
        kind: row.5,
        metadata_rev: row.6,
        completed_lessons,
        valid_lessons,
        readiness: readiness.into(),
        open_issue_count,
        last_access_at: row.7,
        sources,
        entities,
        issues,
    }
    }).collect())
}

pub(crate) fn sync_linked_item_dependencies(
    tx: &rusqlite::Connection,
    topic_id: &str,
    entity_id: &str,
    rev_id: &str,
    payload: &TemplatePayload,
) -> Result<(), DomainError> {
    sync_linked_item_dependencies_with_policy(tx,topic_id,entity_id,rev_id,payload,
        crate::app_services::learning_service::CompletionReferencePolicy::Playable)
}

pub(crate) fn sync_linked_item_dependencies_with_policy(
    tx: &rusqlite::Connection,
    topic_id: &str,
    entity_id: &str,
    rev_id: &str,
    payload: &TemplatePayload,
    policy: crate::app_services::learning_service::CompletionReferencePolicy,
) -> Result<(), DomainError> {
    let linked = match payload {
        TemplatePayload::GT03 { question_ref: Some(r), .. } if !r.trim().is_empty() => Some((r.trim(), "question_ref")),
        TemplatePayload::GT04 { cloze_ref: Some(r), .. } if !r.trim().is_empty() => Some((r.trim(), "cloze_ref")),
        _ => None,
    };
    let Some((target_id, ref_field)) = linked else {
        return Ok(());
    };
    if target_id == entity_id {
        return Err(DomainError::invalid_input(ref_field, "Mục không thể tự tham chiếu chính nó."));
    }
    let target_row: Option<(Option<String>, Option<String>)> = tx
        .query_row(
            "SELECT current_revision_id, template_id
             FROM entities
             WHERE id = ?1 AND topic_id = ?2 AND deleted_at IS NULL",
            params![target_id, topic_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let Some((Some(target_rev), Some(target_tpl))) = target_row else {
        return Err(DomainError::not_found(
            "CONTENT_NOT_FOUND",
            "Mục được tham chiếu không tồn tại trong cùng chủ đề.",
        ));
    };
    let valid_target = match ref_field {
        "question_ref" => target_tpl == "Q-T01",
        "cloze_ref" => target_tpl == "Q-T04" || target_tpl == "G-T04",
        _ => false,
    };
    if !valid_target {
        return Err(DomainError::invalid_input(
            ref_field,
            "Loại nội dung được tham chiếu không khớp với mẫu Mini Game.",
        ));
    }
    if matches!(payload,TemplatePayload::GT04 {..}) {
        crate::app_services::learning_service::resolve_gt04_db_with_policy(tx,payload,topic_id,policy)?;
    }
    let mut edges: Vec<(String, String)> = {
        let mut st = tx
            .prepare(
                "SELECT e.id, cd.target_entity_id
                 FROM entities e
                 JOIN content_dependencies cd ON cd.owner_revision_id = e.current_revision_id
                 WHERE e.topic_id = ?1 AND e.deleted_at IS NULL AND e.id != ?2",
            )
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        let rows = st
            .query_map(params![topic_id, entity_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        rows
    };
    edges.push((entity_id.to_string(), target_id.to_string()));
    if crate::domain::validator::has_dependency_cycle(&edges) {
        return Err(DomainError::invalid_input(
            ref_field,
            "Tham chiếu tạo thành vòng lặp phụ thuộc.",
        ));
    }
    tx.execute(
        "INSERT OR IGNORE INTO content_dependencies (owner_revision_id, target_entity_id, target_revision_id, dep_kind)
         VALUES (?1, ?2, ?3, 'linked_item')",
        params![rev_id, target_id, &target_rev],
    )
    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    Ok(())
}

fn summarize_payload_preview(v: &Value) -> Option<String> {
    let mut parts = Vec::new();
    for key in ["title", "definition", "explanation", "question", "statement", "text", "situation"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                parts.push(t.to_string());
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" — "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_services::import_service::{ImportService, StartImportPayload};
    use tempfile::tempdir;

    thread_local! { static SOURCE_IO_HOOK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) }; }
    pub(super) fn source_io_checkpoint() {
        let hook = SOURCE_IO_HOOK.with(|slot| slot.borrow_mut().take());
        if let Some(hook) = hook { hook(); }
    }
    #[test]
    fn wave6_source_read_pin_survives_topic_deletion_and_gc() {
        for operation in 0..3 {
            let d=tempdir().unwrap();let boot=Arc::new(AppBootstrap::start(&d.path().join("data"),&d.path().join("cache")).unwrap());
            let source=d.path().join("source.md");fs::write(&source,"# Chapter\n## Lesson\nPinned source body.\n").unwrap();
            let import=ImportService::new(boot.clone());let handles=import.register_native_paths(&[source]);let(batch,_)=import.start_import("w6-pin-import",None,&StartImportPayload{handle_ids:vec![handles[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();let job=import.process_job(&batch.job_ids[0]).unwrap().0;let topic=job.published_topic_ids[0].clone();
            let lib=LibraryService::new(boot.clone());let sid=lib.get_topic_detail(None,&topic).unwrap().sources[0].id.clone();let sha:String=boot.db.lock_writer().unwrap().query_row("SELECT blob_sha256 FROM document_versions WHERE id=?1",[&sid],|r|r.get(0)).unwrap();
            let delete_lib=LibraryService::new(boot.clone());let hook_boot=boot.clone();let hook_sha=sha.clone();
            SOURCE_IO_HOOK.with(|slot|*slot.borrow_mut()=Some(Box::new(move||{
                let impact=delete_lib.get_delete_topics_impact(None,&[topic.clone()]).unwrap();delete_lib.delete_topics("w6-pin-delete",None,&[topic],Some(&impact.token)).unwrap();
                assert!(hook_boot.blobs.read().unwrap().resolve_blob_path(&hook_sha).is_ok(),"source collected while IO is pending");
            })));
            match operation {
                0=>assert!(lib.render_source_page(None,&sid,1,100.0,None).unwrap().text_content.unwrap().contains("Pinned source body")),
                1=>{let copied=lib.prepare_external_source_file(None,&sid).unwrap();assert!(fs::read_to_string(copied).unwrap().contains("Pinned source body"));},
                _=>{let target=d.path().join("export.md");assert!(lib.export_original_source(None,&sid,&target).unwrap());assert!(fs::read_to_string(target).unwrap().contains("Pinned source body"));}
            }
            boot.db.gc_pending_source_blobs(&boot.blobs).unwrap();assert!(boot.blobs.read().unwrap().resolve_blob_path(&sha).is_err());
        }
    }

    #[test]
    fn library_crud_duplicate_export_and_fts5_no_answer_leak() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());

        let md = dir.path().join("Kiến Thức.md");
        fs::write(&md, "# Chương 1\n## Bài 1\nPrompt là SECRET_ANSWER_XYZ_999 giúp điều khiển AI.\n").unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("r1", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();

        // FTS5 finds accent-folded Vietnamese title ("kien thuc")
        let hits = lib.search(Some(&gen), "kien thuc", 20).unwrap();
        assert!(!hits.is_empty());

        // DSH-T17: FTS5 MUST NOT return locked flashcard/QA answer text!
        let leak_hits = lib.search(Some(&gen), "SECRET_ANSWER_XYZ_999", 20).unwrap();
        assert!(leak_hits.is_empty());

        // Folder CRUD + move + duplicate + export JSON
        let (folder, _) = lib.create_folder("rf1", Some(&gen), "Công nghệ").unwrap();
        lib.move_topics("rm1", Some(&gen), &[tid.clone()], &folder.id).unwrap();
        let (dup, _) = lib.duplicate_topic("rd1", Some(&gen), &tid, None, Some(&folder.id)).unwrap();
        assert_ne!(dup.id, tid);

        let export_path = dir.path().join("out.json");
        let count = lib.export_knowledge_json(Some(&gen), &[tid.clone()], &export_path).unwrap();
        assert_eq!(count, 1);

        // Delete folder safely moves topics back to Chưa phân loại
        let (moved_back, _) = lib.delete_folder("rdf1", Some(&gen), &folder.id).unwrap();
        assert_eq!(moved_back.len(), 2);

        // Delete topic requires valid impact_token
        let impact = lib.get_delete_topics_impact(Some(&gen), &[dup.id.clone()]).unwrap();
        let (deleted, _) = lib.delete_topics("rdel1", Some(&gen), &[dup.id.clone()], Some(&impact.token)).unwrap();
        assert_eq!(deleted.len(), 1);
    }

    #[test]
    fn reprocess_proposal_apply_updates_target_entity_and_create_practice_works() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());

        let md = dir.path().join("Notes.md");
        fs::write(&md, "# Chương 1\n## Bài 1\nPrompt là chỉ dẫn đầu vào cho AI.\n").unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("ri", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();

        // Create practice flashcard entity via UI-016 editor endpoint
        let (created_fc, _) = lib.create_practice_entity(
            "rcp1",
            Some(&gen),
            &tid,
            None,
            "Thẻ mới",
            &TemplatePayload::FT01 {
                question: "Token là gì?".into(),
                answer: "Đơn vị văn bản nhỏ nhất.".into(),
                explanation: Some("Mô hình xử lý theo token.".into()),
            },
        ).unwrap();
        assert_eq!(created_fc.kind, "flashcard");
        assert_eq!(created_fc.template_id.as_deref(), Some("F-T01"));

        let draft_payload = TemplatePayload::FT01 {
            question: "Bản nháp?".into(),
            answer: "Nội dung nháp.".into(),
            explanation: None,
        };
        lib.save_content_draft("rdraft", Some(&gen), &created_fc.id, &draft_payload).unwrap();
        let loaded_draft = lib.load_content_draft(Some(&gen), &created_fc.id).unwrap();
        assert_eq!(loaded_draft, Some(draft_payload));

        // Reprocess creates linked proposal with target_entity_id + preview strings
        let (prop_ids, _) = imp.reprocess_document("rrep", Some(&gen), &tid, None).unwrap();
        assert!(!prop_ids.is_empty());
        let detail = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        let prop = detail.issues.iter().find(|i| i.kind == "proposal").unwrap();
        assert!(prop.target_entity_id.is_some());
        assert!(prop.proposed_text.is_some());

        // Apply updates target entity revision & resolves issue
        let (applied, _) = lib.resolve_or_dismiss_issue("rapply", Some(&gen), &prop.id, "apply").unwrap();
        assert!(applied);
        let detail_after = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        assert!(detail_after.issues.iter().all(|i| i.id != prop.id));

        // create_practice_entity rejects unknown topic_id
        assert!(lib
            .create_practice_entity(
                "rbadtop",
                Some(&gen),
                "non-existent-topic",
                None,
                "Test",
                &TemplatePayload::FT01 {
                    question: "Q?".into(),
                    answer: "A.".into(),
                    explanation: None,
                },
            )
            .is_err());
    }

    #[test]
    fn fts5_syncs_on_duplicate_and_detach_source() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());

        let md = dir.path().join("QuantumUniqueSrc.md");
        std::fs::write(&md, "# Chương 1\n## Bài lượng tử\nQubit là đơn vị thông tin lượng tử.\n").unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("rfts1", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();

        // Duplicate topic -> cloned entities searchable in FTS5
        let (dup, _) = lib.duplicate_topic("rfts-dup", Some(&gen), &tid, Some("Bản sao Lượng tử"), None).unwrap();
        let hits = lib.search(Some(&gen), "Bản sao Lượng tử", 10).unwrap();
        assert!(hits.iter().any(|h| h.topic_id == dup.id));

        // Detach source -> source FTS5 row removed for that topic (while present before detach)
        let before_src_hits = lib.search(Some(&gen), "QuantumUniqueSrc", 20).unwrap();
        assert!(before_src_hits.iter().any(|h| h.topic_id == dup.id && h.group_kind == "source"));
        let src_id = dup.sources[0].id.clone();
        lib.detach_source("rfts-det", Some(&gen), &dup.id, &src_id).unwrap();
        let src_hits = lib.search(Some(&gen), "QuantumUniqueSrc", 20).unwrap();
        assert!(src_hits.iter().all(|h| !(h.topic_id == dup.id && h.group_kind == "source")));

        // CRIT-1: create_practice_entity allows creating a slide under an existing lesson and rejects non-lesson parent
        let les_id = dup.entities.iter().find(|e| e.kind == "lesson").unwrap().id.clone();
        let ch_id = dup.entities.iter().find(|e| e.kind == "chapter").unwrap().id.clone();
        let slide_payload = TemplatePayload::ST02 {
            title: "Slide thêm mới".into(),
            definition: "Định nghĩa slide mới".into(),
            explanation: "Diễn giải chi tiết.".into(),
            example: None,
        };
        let (created_slide, _) = lib
            .create_practice_entity("radd-sl-ok", Some(&gen), &dup.id, Some(&les_id), "Slide thêm mới", &slide_payload)
            .unwrap();
        assert_eq!(created_slide.kind, "slide");
        assert!(lib
            .create_practice_entity("radd-sl-bad", Some(&gen), &dup.id, Some(&ch_id), "Slide sai cha", &slide_payload)
            .is_err());

        // H-22: delete_topics rejects STALE_IMPACT when topic entities change after token issuance
        let impact = lib.get_delete_topics_impact(Some(&gen), &[dup.id.clone()]).unwrap();
        lib.create_practice_entity(
            "radd-fc-drift",
            Some(&gen),
            &dup.id,
            None,
            "Thẻ mới gây drift",
            &TemplatePayload::FT01 {
                question: "Drift?".into(),
                answer: "Có.".into(),
                explanation: None,
            },
        )
        .unwrap();
        let stale_err = lib
            .delete_topics("rdel-stale", Some(&gen), &[dup.id.clone()], Some(&impact.token))
            .unwrap_err();
        assert_eq!(stale_err.code, "STALE_IMPACT");

        // M-28: FTS5 search tolerates control chars / NUL bytes without crashing
        let safe_hits = lib.search(Some(&gen), "Lượng\0\x01tử", 10).unwrap();
        assert!(safe_hits.len() <= 10);
    }

    #[test]
    fn ocr_review_rejects_malformed_persisted_and_legacy_context() {
        let title = "Vùng chưa thể trích xuất rõ (pdf-p2-unresolved)";
        let reason = "unreadable_scan_page";
        let context = |old: Option<&str>, title: &str| {
            review_issue_source_context(old, Some("legacy".into()), title, reason)
        };
        let valid = r#"{"ocr_source_context":{"source_version_id":"pdf","locator":{"kind":"pdf_page","page":2,"rects":[[0,0,1,1]],"block_id":"pdf-p2-unresolved"}}}"#;
        assert_eq!(context(Some(valid), title).unwrap().source_version_id, "pdf");
        for invalid in [
            valid.replace(",\"block_id\":\"pdf-p2-unresolved\"", ""),
            valid.replace("\"pdf-p2-unresolved\"", "\"\""),
            valid.replace("\"page\":2", "\"page\":1"),
            "{broken".into(),
        ] {
            assert!(context(Some(&invalid), title).is_none(), "{invalid}");
        }
        assert_eq!(context(None, title).unwrap().source_version_id, "legacy");
        assert!(context(None, &title.replace("-p2-", "-p02-")).is_none());
    }
}
