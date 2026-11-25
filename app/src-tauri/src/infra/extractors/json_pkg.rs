use crate::domain::types::{DomainError, Id, TemplatePayload, TopicKind};
use crate::domain::validator::validate_template_payload;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub const KNOWLEDGE_PACKAGE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnowledgePackageV1 {
    pub package_type: String, // must be "knowledge"
    pub schema_version: u32,  // must be 1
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageNode {
    pub id: Id,
    pub parent_id: Option<Id>,
    pub kind: String,
    pub sort_order: i64,
    pub title: String,
    pub payload: Option<TemplatePayload>,
    #[serde(default)]
    pub dependency_ids: Vec<Id>,
    #[serde(default)]
    pub source_version_ids: Vec<Id>,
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
    pub entities: Vec<PackageNode>,
}

pub fn parse_knowledge_package_file(path: &Path) -> Result<KnowledgePackageV1, DomainError> {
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
    if pkg.schema_version != KNOWLEDGE_PACKAGE_SCHEMA_VERSION {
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
        for node in &t.entities {
            if let Some(ref payload) = node.payload {
                validate_template_payload(payload).into_domain_error()?;
            }
        }
    }

    Ok(pkg)
}

/// Two-pass deterministic ID remapping for safe package import (Spec H §1):
/// Pass 1 assigns fresh UUIDs to every topic, source, and entity.
/// Pass 2 rewrites all `parent_id`, `dependency_ids`, `source_version_ids`, and linked refs.
pub fn remap_package_ids(pkg: &KnowledgePackageV1) -> KnowledgePackageV1 {
    let mut out = pkg.clone();
    for topic in &mut out.topics {
        let mut id_map: HashMap<Id, Id> = HashMap::new();
        let new_topic_id = Uuid::new_v4().to_string();
        id_map.insert(topic.id.clone(), new_topic_id.clone());
        topic.id = new_topic_id;

        for src in &mut topic.sources {
            let nid = Uuid::new_v4().to_string();
            id_map.insert(src.id.clone(), nid.clone());
            src.id = nid;
        }
        for ent in &mut topic.entities {
            let nid = Uuid::new_v4().to_string();
            id_map.insert(ent.id.clone(), nid.clone());
            ent.id = nid;
        }

        // Pass 2: rewrite references
        for ent in &mut topic.entities {
            if let Some(ref pid) = ent.parent_id {
                if let Some(mapped) = id_map.get(pid) {
                    ent.parent_id = Some(mapped.clone());
                }
            }
            for dep in &mut ent.dependency_ids {
                if let Some(mapped) = id_map.get(dep) {
                    *dep = mapped.clone();
                }
            }
            for sv in &mut ent.source_version_ids {
                if let Some(mapped) = id_map.get(sv) {
                    *sv = mapped.clone();
                }
            }
            if let Some(TemplatePayload::GT03 { question_ref, .. }) = &mut ent.payload {
                if let Some(qref) = question_ref {
                    if let Some(mapped) = id_map.get(qref) {
                        *qref = mapped.clone();
                    }
                }
            }
            if let Some(TemplatePayload::GT04 { cloze_ref, .. }) = &mut ent.payload {
                if let Some(cref) = cloze_ref {
                    if let Some(mapped) = id_map.get(cref) {
                        *cref = mapped.clone();
                    }
                }
            }
        }
    }
    out
}
