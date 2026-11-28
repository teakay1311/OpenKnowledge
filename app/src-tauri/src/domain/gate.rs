use crate::domain::types::{Id, NodeStatus, TopicKind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GateDecision {
    Eligible,
    Locked {
        missing_ids: Vec<Id>,
    },
    Unavailable {
        reason: String,
        affected_ids: Vec<Id>,
    },
}

#[derive(Debug, Clone)]
pub struct ChapterGateSnapshot {
    pub chapter_id: Id,
    pub ever_read_complete: bool,
    pub current_read_complete: bool,
    pub missing_lesson_ids: Vec<Id>,
    pub summary_missing: bool,
    pub summary_unavailable: bool,
    pub summary_id: Option<Id>,
    /// Map of KU ID -> learned compatible revision ID
    pub learned_ku_revisions: HashMap<Id, Id>,
}

#[derive(Debug, Clone)]
pub struct DependencyRequirement {
    pub entity_id: Id,
    pub required_revision_id: Id,
    pub active_status: NodeStatus,
    pub is_deleted: bool,
}

#[derive(Debug, Clone)]
pub struct GateEvaluationInput {
    pub item_id: Id,
    pub item_status: NodeStatus,
    pub item_deleted: bool,
    pub topic_kind: TopicKind,
    pub required_chapter_ids: Vec<Id>,
    pub dependencies: Vec<DependencyRequirement>,
    pub chapters: HashMap<Id, ChapterGateSnapshot>,
    /// Entities whose required reading/summary revision was updated and not yet re-read
    pub impacted_ku_ids: HashSet<Id>,
}

/// RULE-GATE — Single authoritative owner (Spec A §7, F3-08..F3-10).
/// Never accepts `eligible` from frontend; never uses duration or accuracy as a gate.
pub fn evaluate_learning_gate(input: &GateEvaluationInput) -> GateDecision {
    if input.item_deleted || input.item_status != NodeStatus::Valid {
        let reason = if input.item_status == NodeStatus::Suspended {
            "item_suspended"
        } else {
            "item_not_active_valid"
        };
        return GateDecision::Unavailable {
            reason: reason.to_string(),
            affected_ids: vec![input.item_id.clone()],
        };
    }

    let mut invalid_deps = Vec::new();
    for dep in &input.dependencies {
        if dep.is_deleted || dep.active_status != NodeStatus::Valid {
            invalid_deps.push(dep.entity_id.clone());
        }
    }
    if !invalid_deps.is_empty() {
        return GateDecision::Unavailable {
            reason: "dependency_invalid_or_suspended".to_string(),
            affected_ids: invalid_deps,
        };
    }

    // Explicit validated standalone practice bypasses chapter gate when all dependencies valid
    if input.topic_kind == TopicKind::StandalonePractice {
        return GateDecision::Eligible;
    }

    if input.required_chapter_ids.is_empty() {
        return GateDecision::Unavailable {
            reason: "missing_required_chapter_scope".to_string(),
            affected_ids: vec![input.item_id.clone()],
        };
    }

    let mut missing_ids = Vec::new();
    let mut learned_kus: HashMap<Id, Id> = HashMap::new();

    for ch_id in &input.required_chapter_ids {
        let Some(ch) = input.chapters.get(ch_id) else {
            return GateDecision::Unavailable {
                reason: "chapter_not_found".to_string(),
                affected_ids: vec![ch_id.clone()],
            };
        };

        if ch.summary_unavailable {
            return GateDecision::Unavailable {
                reason: "chapter_summary_unavailable".into(),
                affected_ids: vec![ch.summary_id.clone().unwrap_or_else(|| ch_id.clone())],
            };
        }
        if !ch.ever_read_complete {
            let mut ch_missing = false;
            for lid in &ch.missing_lesson_ids {
                ch_missing = true;
                if !missing_ids.contains(lid) {
                    missing_ids.push(lid.clone());
                }
            }
            if ch.summary_missing {
                ch_missing = true;
                let sid = ch.summary_id.clone().unwrap_or_else(|| ch_id.clone());
                if !missing_ids.contains(&sid) {
                    missing_ids.push(sid);
                }
            }
            if !ch_missing {
                return GateDecision::Unavailable {
                    reason: "chapter_incomplete_no_lessons".to_string(),
                    affected_ids: vec![ch_id.clone()],
                };
            }
        }
        for (ku_id, rev) in &ch.learned_ku_revisions {
            learned_kus.insert(ku_id.clone(), rev.clone());
        }
    }

    if !missing_ids.is_empty() {
        return GateDecision::Locked { missing_ids };
    }

    // Check every required dependency KU has a compatible learned revision and is not impacted by an unread update
    let mut locked_deps = Vec::new();
    for dep in &input.dependencies {
        if input.impacted_ku_ids.contains(&dep.entity_id) {
            locked_deps.push(dep.entity_id.clone());
            continue;
        }
        match learned_kus.get(&dep.entity_id) {
            Some(learned_rev) if learned_rev == &dep.required_revision_id => {}
            _ => locked_deps.push(dep.entity_id.clone()),
        }
    }

    if !locked_deps.is_empty() {
        return GateDecision::Locked {
            missing_ids: locked_deps,
        };
    }

    GateDecision::Eligible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f3_08_lessons_complete_without_summary_remains_locked() {
        let mut chapters = HashMap::new();
        chapters.insert(
            "ch-1".into(),
            ChapterGateSnapshot {
                chapter_id: "ch-1".into(),
                ever_read_complete: false,
                current_read_complete: false,
                missing_lesson_ids: vec![],
                summary_missing: true,
                summary_unavailable: false,
                summary_id: Some("sum-1".into()),
                learned_ku_revisions: HashMap::new(),
            },
        );
        let d = evaluate_learning_gate(&GateEvaluationInput {
            item_id: "fc-1".into(),
            item_status: NodeStatus::Valid,
            item_deleted: false,
            topic_kind: TopicKind::Structured,
            required_chapter_ids: vec!["ch-1".into()],
            dependencies: vec![],
            chapters,
            impacted_ku_ids: HashSet::new(),
        });
        assert_eq!(d, GateDecision::Locked { missing_ids: vec!["sum-1".into()] });
    }

    #[test]
    fn f3_09_old_unaffected_ku_stays_eligible_while_new_ku_locked() {
        let mut learned = HashMap::new();
        learned.insert("ku-old".into(), "rev-1".into());
        let mut chapters = HashMap::new();
        chapters.insert(
            "ch-1".into(),
            ChapterGateSnapshot {
                chapter_id: "ch-1".into(),
                ever_read_complete: true,
                current_read_complete: false, // updated chapter has a new unread lesson
                missing_lesson_ids: vec!["les-new".into()],
                summary_missing: false,
                summary_unavailable: false,
                summary_id: Some("sum-1".into()),
                learned_ku_revisions: learned,
            },
        );

        let old_item = evaluate_learning_gate(&GateEvaluationInput {
            item_id: "fc-old".into(),
            item_status: NodeStatus::Valid,
            item_deleted: false,
            topic_kind: TopicKind::Structured,
            required_chapter_ids: vec!["ch-1".into()],
            dependencies: vec![DependencyRequirement {
                entity_id: "ku-old".into(),
                required_revision_id: "rev-1".into(),
                active_status: NodeStatus::Valid,
                is_deleted: false,
            }],
            chapters: chapters.clone(),
            impacted_ku_ids: HashSet::new(),
        });
        assert_eq!(old_item, GateDecision::Eligible);

        let new_item = evaluate_learning_gate(&GateEvaluationInput {
            item_id: "fc-new".into(),
            item_status: NodeStatus::Valid,
            item_deleted: false,
            topic_kind: TopicKind::Structured,
            required_chapter_ids: vec!["ch-1".into()],
            dependencies: vec![DependencyRequirement {
                entity_id: "ku-new".into(),
                required_revision_id: "rev-2".into(),
                active_status: NodeStatus::Valid,
                is_deleted: false,
            }],
            chapters,
            impacted_ku_ids: HashSet::new(),
        });
        assert_eq!(new_item, GateDecision::Locked { missing_ids: vec!["ku-new".into()] });
    }

    #[test]
    fn f3_10_suspended_item_is_unavailable_not_locked() {
        let d = evaluate_learning_gate(&GateEvaluationInput {
            item_id: "fc-susp".into(),
            item_status: NodeStatus::Suspended,
            item_deleted: false,
            topic_kind: TopicKind::StandalonePractice,
            required_chapter_ids: vec![],
            dependencies: vec![],
            chapters: HashMap::new(),
            impacted_ku_ids: HashSet::new(),
        });
        assert_eq!(
            d,
            GateDecision::Unavailable {
                reason: "item_suspended".into(),
                affected_ids: vec!["fc-susp".into()],
            }
        );
    }
    #[test]
    fn unavailable_summary_blocks_even_prior_completion_but_not_standalone_practice() {
        for ever_complete in [false,true] {
            let mut input = GateEvaluationInput {
                item_id: "card".into(), item_status: NodeStatus::Valid, item_deleted: false,
                topic_kind: TopicKind::Structured, required_chapter_ids: vec!["chapter".into()],
                dependencies: vec![], impacted_ku_ids: HashSet::new(),
                chapters: HashMap::from([("chapter".into(), ChapterGateSnapshot {
                    chapter_id:"chapter".into(), ever_read_complete:ever_complete,
                    current_read_complete:false, missing_lesson_ids:vec![],
                    summary_missing:true, summary_unavailable:true, summary_id:Some("summary".into()),
                    learned_ku_revisions:HashMap::new(),
                })]),
            };
            assert_eq!(evaluate_learning_gate(&input),GateDecision::Unavailable {
                reason:"chapter_summary_unavailable".into(), affected_ids:vec!["summary".into()],
            });
            input.topic_kind=TopicKind::StandalonePractice;
            assert_eq!(evaluate_learning_gate(&input),GateDecision::Eligible);
        }
    }

}
