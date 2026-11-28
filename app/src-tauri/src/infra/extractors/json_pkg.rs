use crate::domain::types::{DomainError, Id, TemplatePayload, TopicKind};
use crate::domain::validator::{has_dependency_cycle, validate_template_payload};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub const KNOWLEDGE_PACKAGE_SCHEMA_VERSION_V1: u32 = 1;
pub const KNOWLEDGE_PACKAGE_SCHEMA_VERSION: u32 = 2;
const MAX_PACKAGE_JSON_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB cap

fn default_true() -> bool {
    true
}

fn default_valid_status() -> String {
    "valid".to_string()
}

fn default_available() -> String {
    "available".to_string()
}

fn default_metadata_json() -> String {
    "{}".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgePackageV1 {
    pub package_type: String, // must be "knowledge"
    pub schema_version: u32,  // 1 or 2
    pub exported_at: String,
    pub topics: Vec<PackageTopic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageSourceMeta {
    pub id: Id,
    pub filename: String,
    pub format: String,
    pub sha256: Option<String>,
    pub byte_length: u64,
    #[serde(default)]
    pub page_count: Option<i64>,
    #[serde(default)]
    pub is_missing: bool,
    #[serde(default = "default_metadata_json")]
    pub metadata_json: String,
    #[serde(default = "default_true")]
    pub linked_in_library: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageSourceRef {
    pub id: Id,
    pub source_version_id: Id,
    pub locator_json: String,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default = "default_available")]
    pub availability: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageNode {
    pub id: Id,
    pub parent_id: Option<Id>,
    pub kind: String,
    pub sort_order: i64,
    pub title: String,
    #[serde(default = "default_valid_status")]
    pub status: String,
    pub payload: Option<TemplatePayload>,
    #[serde(default)]
    pub dependency_ids: Vec<Id>,
    #[serde(default)]
    pub source_version_ids: Vec<Id>,
    #[serde(default)]
    pub source_ref_ids: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageTopic {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub folder_name: Option<String>,
    pub kind: TopicKind,
    #[serde(default)]
    pub sources: Vec<PackageSourceMeta>,
    #[serde(default)]
    pub source_refs: Vec<PackageSourceRef>,
    #[serde(default)]
    pub entities: Vec<PackageNode>,
}

pub fn parse_knowledge_package_file(path: &Path) -> Result<KnowledgePackageV1, DomainError> {
    let meta = fs::metadata(path)
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
    if meta.len() > MAX_PACKAGE_JSON_BYTES {
        return Err(DomainError::new(
            "INVALID_PACKAGE",
            "Gói JSON vượt quá giới hạn kích thước cho phép (64 MB).",
            false,
        ));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
    parse_knowledge_package_str(&raw)
}

pub fn parse_knowledge_package_str(raw: &str) -> Result<KnowledgePackageV1, DomainError> {
    let pkg: KnowledgePackageV1 = serde_json::from_str(raw).map_err(|e| {
        DomainError::new(
            "INVALID_PACKAGE",
            format!("invalid knowledge JSON schema: {e}"),
            false,
        )
    })?;

    if pkg.package_type != "knowledge" {
        return Err(DomainError::new(
            "INVALID_PACKAGE",
            "package_type must be 'knowledge' (backup archives cannot be imported via JSON)",
            false,
        ));
    }
    if pkg.schema_version != KNOWLEDGE_PACKAGE_SCHEMA_VERSION_V1
        && pkg.schema_version != KNOWLEDGE_PACKAGE_SCHEMA_VERSION
    {
        return Err(DomainError::new(
            "SCHEMA_UNSUPPORTED",
            format!("unsupported schema_version {}", pkg.schema_version),
            false,
        ));
    }
    if pkg.topics.is_empty() {
        return Err(DomainError::new(
            "INVALID_PACKAGE",
            "knowledge package contains no topics",
            false,
        ));
    }

    for t in &pkg.topics {
        if t.title.trim().is_empty() {
            return Err(DomainError::new(
                "INVALID_PACKAGE",
                "topic title must not be empty",
                false,
            ));
        }
        let mut seen_ids: HashSet<&str> = HashSet::new();
        for s in &t.sources {
            if s.id.trim().is_empty() || !seen_ids.insert(s.id.as_str()) {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    "duplicate or empty source id in knowledge package",
                    false,
                ));
            }
            let fname = s.filename.trim();
            if fname.is_empty()
                || fname.contains('/')
                || fname.contains('\\')
                || fname.contains('\0')
                || fname.contains("..")
            {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    "invalid source filename in knowledge package",
                    false,
                ));
            }
            if !matches!(s.format.as_str(), "pdf" | "docx" | "markdown" | "text" | "json") {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("unsupported source format '{}' in knowledge package", s.format),
                    false,
                ));
            }
            if s.byte_length > i64::MAX as u64 {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    "source byte_length exceeds supported range",
                    false,
                ));
            }
        }
        let mut seen_ref_ids: HashSet<&str> = HashSet::new();
        for r in &t.source_refs {
            if r.id.trim().is_empty() || !seen_ref_ids.insert(r.id.as_str()) {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    "duplicate or empty source_ref id in knowledge package",
                    false,
                ));
            }
            if !seen_ids.contains(r.source_version_id.as_str()) {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("source_ref '{}' references unknown source_version_id '{}'", r.id, r.source_version_id),
                    false,
                ));
            }
            if r.locator_json.trim().len() <= 2
                || serde_json::from_str::<serde_json::Value>(&r.locator_json).is_err()
            {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("source_ref '{}' has invalid locator_json", r.id),
                    false,
                ));
            }
            if !matches!(r.availability.as_str(), "available" | "missing") {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("source_ref '{}' has invalid availability '{}'", r.id, r.availability),
                    false,
                ));
            }
        }
        // Pass 1: collect all entity IDs and validate kinds/payloads before checking cross-references (fixes forward refs C-02)
        let mut entity_kinds: HashMap<&str, &str> = HashMap::new();
        let mut edges: Vec<(Id, Id)> = Vec::new();
        let mut parent_edges: Vec<(Id, Id)> = Vec::new();
        for node in &t.entities {
            if node.id.trim().is_empty() || entity_kinds.contains_key(node.id.as_str()) {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    "duplicate or empty entity id in knowledge package",
                    false,
                ));
            }
            if !matches!(
                node.kind.as_str(),
                "chapter" | "lesson" | "summary" | "slide" | "ku" | "flashcard" | "question" | "game_content"
            ) {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("unsupported entity kind '{}' in knowledge package", node.kind),
                    false,
                ));
            }
            if !matches!(node.status.as_str(), "valid" | "quarantined" | "suspended") {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("unsupported entity status '{}' in knowledge package", node.status),
                    false,
                ));
            }
            if node.kind == "ku" && node.title.trim().is_empty() {
                return Err(DomainError::new("INVALID_PACKAGE",format!("Knowledge unit '{}' is missing its statement.",node.id),false));
            }
            if node.kind == "chapter" && node.parent_id.is_some() {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("chapter '{}' must not have a parent_id", node.id),
                    false,
                ));
            }
            let requires_payload = matches!(
                node.kind.as_str(),
                "slide" | "summary" | "flashcard" | "question" | "game_content"
            );
            if requires_payload && node.payload.is_none() {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("entity '{}' of kind '{}' requires a template payload", node.id, node.kind),
                    false,
                ));
            }
            if !requires_payload && node.payload.is_some() {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("structural entity '{}' of kind '{}' must not carry a template payload", node.id, node.kind),
                    false,
                ));
            }
            if let Some(ref payload) = node.payload {
                let expected = payload.expected_entity_kind().as_str();
                let kind_ok = expected == node.kind.as_str()
                    || (matches!(payload, TemplatePayload::ST08 { .. }) && node.kind.as_str() == "summary");
                if !kind_ok {
                    return Err(DomainError::new(
                        "INVALID_PACKAGE",
                        format!("entity kind '{}' does not match template '{}'", node.kind, payload.template_id()),
                        false,
                    ));
                }
                validate_template_payload(payload).into_domain_error()?;
            }
            entity_kinds.insert(node.id.as_str(), node.kind.as_str());
            for dep in &node.dependency_ids {
                edges.push((node.id.clone(), dep.clone()));
            }
            if let Some(ref pid) = node.parent_id {
                parent_edges.push((node.id.clone(), pid.clone()));
            }
        }
        // Pass 2: validate forward/backward references & parent tree invariants against full entity_kinds map
        for node in &t.entities {
            if let Some(ref pid) = node.parent_id {
                let Some(parent_kind) = entity_kinds.get(pid.as_str()).copied() else {
                    return Err(DomainError::new(
                        "INVALID_PACKAGE",
                        format!("entity '{}' references missing parent_id '{pid}'", node.id),
                        false,
                    ));
                };
                let parent_ok = match node.kind.as_str() {
                    "lesson" | "summary" => parent_kind == "chapter",
                    "slide" => parent_kind == "lesson",
                    "flashcard" | "question" | "game_content" | "ku" => {
                        matches!(parent_kind, "chapter" | "lesson")
                    }
                    _ => false,
                };
                if !parent_ok {
                    return Err(DomainError::new(
                        "INVALID_PACKAGE",
                        format!("entity '{}' of kind '{}' has invalid parent kind '{}'", node.id, node.kind, parent_kind),
                        false,
                    ));
                }
            } else if matches!(node.kind.as_str(), "lesson" | "summary" | "slide") {
                return Err(DomainError::new(
                    "INVALID_PACKAGE",
                    format!("entity '{}' of kind '{}' requires parent_id", node.id, node.kind),
                    false,
                ));
            }
            for sv in &node.source_version_ids {
                if !seen_ids.contains(sv.as_str()) {
                    return Err(DomainError::new(
                        "INVALID_PACKAGE",
                        format!("entity '{}' references unknown source_version_id '{sv}'", node.id),
                        false,
                    ));
                }
            }
            for ref_id in &node.source_ref_ids {
                if !seen_ref_ids.contains(ref_id.as_str()) {
                    return Err(DomainError::new(
                        "INVALID_PACKAGE",
                        format!("entity '{}' references unknown source_ref_id '{ref_id}'", node.id),
                        false,
                    ));
                }
            }
            if let Some(ref payload) = node.payload {
                match payload {
                    TemplatePayload::GT03 { question_ref: Some(qref), .. }
                        if !entity_kinds.contains_key(qref.as_str()) =>
                    {
                        return Err(DomainError::new(
                            "INVALID_PACKAGE",
                            format!("G-T03 question_ref '{qref}' does not exist in topic"),
                            false,
                        ));
                    }
                    TemplatePayload::GT04 { cloze_ref: Some(cref), .. }
                        if !entity_kinds.contains_key(cref.as_str()) =>
                    {
                        return Err(DomainError::new(
                            "INVALID_PACKAGE",
                            format!("G-T04 cloze_ref '{cref}' does not exist in topic"),
                            false,
                        ));
                    }
                    _ => {}
                }
            }
        }
        for node in &t.entities {
            if let Some(owner @ TemplatePayload::GT04 {..})=&node.payload {
                crate::domain::compilers::resolve_gt04_reference(owner,|id| {
                    t.entities.iter().find(|node|node.id==id).and_then(|node|node.payload.clone())
                        .ok_or_else(||DomainError::new("CONTENT_INVALID","Completion reference missing.",false))
                }).map_err(|e|DomainError::new("INVALID_PACKAGE",e.message_key,false))?;
            }
        }
        if has_dependency_cycle(&edges) || has_dependency_cycle(&parent_edges) {
            return Err(DomainError::new(
                "INVALID_PACKAGE",
                "knowledge package contains a dependency or parent cycle",
                false,
            ));
        }
    }

    Ok(pkg)
}

/// Two-pass deterministic ID remapping for safe package import (Spec H §1):
/// Pass 1 assigns fresh UUIDs to every topic, source, and entity.
/// Pass 2 rewrites all `parent_id`, `dependency_ids`, `source_version_ids`, and linked refs,
/// dropping any foreign/unmapped IDs so imported packages cannot reference outside entities.
pub fn remap_package_ids(pkg: &KnowledgePackageV1) -> KnowledgePackageV1 {
    let mut out = pkg.clone();
    for topic in &mut out.topics {
        let mut source_map: HashMap<Id, Id> = HashMap::new();
        topic.id = Uuid::new_v4().to_string();

        for src in &mut topic.sources {
            let nid = Uuid::new_v4().to_string();
            source_map.insert(src.id.clone(), nid.clone());
            src.id = nid;
        }
        let mut ref_map: HashMap<Id, Id> = HashMap::new();
        for sref in &mut topic.source_refs {
            let nid = Uuid::new_v4().to_string();
            ref_map.insert(sref.id.clone(), nid.clone());
            sref.id = nid;
            if let Some(mapped_sv) = source_map.get(&sref.source_version_id) {
                sref.source_version_id = mapped_sv.clone();
            }
        }
        let mut entity_map: HashMap<Id, Id> = HashMap::new();
        for ent in &mut topic.entities {
            let nid = Uuid::new_v4().to_string();
            entity_map.insert(ent.id.clone(), nid.clone());
            ent.id = nid;
        }

        // Pass 2: rewrite references strictly within the imported topic
        for ent in &mut topic.entities {
            ent.parent_id = ent
                .parent_id
                .as_ref()
                .and_then(|pid| entity_map.get(pid).cloned());
            ent.dependency_ids = ent
                .dependency_ids
                .iter()
                .filter_map(|dep| entity_map.get(dep).cloned())
                .collect();
            ent.source_version_ids = ent
                .source_version_ids
                .iter()
                .filter_map(|sv| source_map.get(sv).cloned())
                .collect();
            ent.source_ref_ids = ent
                .source_ref_ids
                .iter()
                .filter_map(|rid| ref_map.get(rid).cloned())
                .collect();
            match &mut ent.payload {
                Some(TemplatePayload::ST05 { ordered_steps, .. }) => {
                    for step in ordered_steps {
                        step.dependency_refs = step
                            .dependency_refs
                            .iter()
                            .filter_map(|r| entity_map.get(r).cloned())
                            .collect();
                    }
                }
                Some(TemplatePayload::ST08 { key_points, .. }) => {
                    for kp in key_points {
                        kp.dependency_refs = kp
                            .dependency_refs
                            .iter()
                            .filter_map(|r| entity_map.get(r).cloned())
                            .collect();
                    }
                }
                Some(TemplatePayload::GT01 { pairs, .. }) => {
                    for pair in pairs {
                        pair.dependency_refs = pair
                            .dependency_refs
                            .iter()
                            .filter_map(|r| entity_map.get(r).cloned())
                            .collect();
                    }
                }
                Some(TemplatePayload::GT02 { ordered_steps, .. }) => {
                    for step in ordered_steps {
                        step.dependency_refs = step
                            .dependency_refs
                            .iter()
                            .filter_map(|r| entity_map.get(r).cloned())
                            .collect();
                    }
                }
                Some(TemplatePayload::GT03 { question_ref, .. }) => {
                    *question_ref = question_ref
                        .as_ref()
                        .and_then(|qref| entity_map.get(qref).cloned());
                }
                Some(TemplatePayload::GT04 { cloze_ref, .. }) => {
                    *cloze_ref = cloze_ref
                        .as_ref()
                        .and_then(|cref| entity_map.get(cref).cloned());
                }
                _ => {}
            }
        }
    }
    out
}
