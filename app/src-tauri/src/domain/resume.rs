use crate::domain::types::Id;
use serde::{Deserialize, Serialize};

/// Canonical Daily Review CTA action (Spec C §5, §9.2)
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DailyReviewAction {
    ResumeDue,
    StartDue,
    ResumeNew,
    StartNew,
    ResumeExtra,
    StartExtra,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyReviewInput {
    pub global_due_session_id: Option<Id>,
    pub global_due_ready_unique: usize,
    pub global_due_waiting_unique: usize,
    pub global_due_earliest_wait_ms: Option<i64>,
    pub library_due_count: usize,
    pub library_due_topic_count: usize,
    pub global_new_session_id: Option<Id>,
    pub global_new_remaining: usize,
    pub eligible_new_count: usize,
    pub global_extra_session_id: Option<Id>,
    pub global_extra_remaining: usize,
    pub eligible_extra_count: usize,
    pub total_cards_in_library: usize,
    pub locked_cards_count: usize,
    pub suspended_cards_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyReviewDecision {
    pub action: DailyReviewAction,
    pub session_id: Option<Id>,
    pub waiting_only: bool,
    pub earliest_wait_ms: Option<i64>,
    pub reason: Option<String>,
}

/// RULE-DAILY — Exact 8-priority table (Spec C §9.2, F3-05..07, F3-25).
pub fn resolve_daily_review(input: &DailyReviewInput) -> DailyReviewDecision {
    // 1. Unfinished global due session with ready cards
    if let Some(ref sid) = input.global_due_session_id {
        if input.global_due_ready_unique > 0 {
            return DailyReviewDecision {
                action: DailyReviewAction::ResumeDue,
                session_id: Some(sid.clone()),
                waiting_only: false,
                earliest_wait_ms: input.global_due_earliest_wait_ms,
                reason: None,
            };
        }
        // 2. Unfinished global due session waiting only (must finish/wait before starting a new due queue)
        if input.global_due_waiting_unique > 0 {
            return DailyReviewDecision {
                action: DailyReviewAction::ResumeDue,
                session_id: Some(sid.clone()),
                waiting_only: true,
                earliest_wait_ms: input.global_due_earliest_wait_ms,
                reason: Some("waiting_short_step".into()),
            };
        }
    }

    // 3. No active due queue, library has due cards
    if input.library_due_count > 0 {
        return DailyReviewDecision {
            action: DailyReviewAction::StartDue,
            session_id: None,
            waiting_only: false,
            earliest_wait_ms: None,
            reason: None,
        };
    }

    // 4. Paused global new session with remaining eligible cards
    if let Some(ref sid) = input.global_new_session_id {
        if input.global_new_remaining > 0 {
            return DailyReviewDecision {
                action: DailyReviewAction::ResumeNew,
                session_id: Some(sid.clone()),
                waiting_only: false,
                earliest_wait_ms: None,
                reason: None,
            };
        }
    }

    // 5. Eligible new cards available
    if input.eligible_new_count > 0 {
        return DailyReviewDecision {
            action: DailyReviewAction::StartNew,
            session_id: None,
            waiting_only: false,
            earliest_wait_ms: None,
            reason: None,
        };
    }

    // 6. Paused global extra session
    if let Some(ref sid) = input.global_extra_session_id {
        if input.global_extra_remaining > 0 {
            return DailyReviewDecision {
                action: DailyReviewAction::ResumeExtra,
                session_id: Some(sid.clone()),
                waiting_only: false,
                earliest_wait_ms: None,
                reason: None,
            };
        }
    }

    // 7. Eligible extra cards available
    if input.eligible_extra_count > 0 {
        return DailyReviewDecision {
            action: DailyReviewAction::StartExtra,
            session_id: None,
            waiting_only: false,
            earliest_wait_ms: None,
            reason: None,
        };
    }

    // 8. No valid card — distinguish exact reason (no cards vs locked vs suspended vs none due)
    let reason = if input.total_cards_in_library == 0 {
        "no_cards"
    } else if input.locked_cards_count > 0 {
        "cards_locked"
    } else if input.suspended_cards_count > 0 {
        "cards_suspended"
    } else {
        "none_due"
    };

    DailyReviewDecision {
        action: DailyReviewAction::None,
        session_id: None,
        waiting_only: false,
        earliest_wait_ms: None,
        reason: Some(reason.into()),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecentAccessRow {
    pub topic_id: Id,
    pub last_access_at: i64,
    pub interaction_seq: i64,
}

/// RULE-RECENT (Spec C §4, F3-26): sort `last_access_at DESC, interaction_seq DESC, topic_id ASC`, max `limit`.
pub fn sort_recent_topics(mut rows: Vec<RecentAccessRow>, limit: usize) -> Vec<RecentAccessRow> {
    rows.sort_by(|a, b| {
        b.last_access_at
            .cmp(&a.last_access_at)
            .then_with(|| b.interaction_seq.cmp(&a.interaction_seq))
            .then_with(|| a.topic_id.cmp(&b.topic_id))
    });
    rows.truncate(limit);
    rows
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResumeActionKind {
    ResumeSession,
    StartLesson,
    StartSummary,
    StartPractice,
    OpenTotalReview,
    PickTopic,
    OpenLibraryOrTasks,
    ImportFirst,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnfinishedSessionCandidate {
    pub session_id: Id,
    pub topic_id: Id,
    pub mode: String,
    pub is_compatible: bool,
    pub last_interaction_at: i64,
    pub interaction_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TopicResumeCandidate {
    pub topic_id: Id,
    pub has_readable: bool,
    pub has_eligible_practice: bool,
    pub next_lesson_id: Option<Id>,
    pub next_summary_chapter_id: Option<Id>,
    pub next_practice_mode: Option<String>,
    pub has_total_review: bool,
    pub last_access_at: Option<i64>,
    pub interaction_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResumeDecision {
    pub action: ResumeActionKind,
    pub topic_id: Option<Id>,
    pub session_id: Option<Id>,
    pub target_entity_id: Option<Id>,
    pub mode: Option<String>,
}

/// RULE-RESUME — 7-priority decision table (Spec C §9.1, F3-01..04).
pub fn resolve_resume(
    prefer_resume_adv05: bool,
    explicit_topic_scope: Option<&str>,
    mut unfinished_sessions: Vec<UnfinishedSessionCandidate>,
    topics: &[TopicResumeCandidate],
    has_any_active_topic_or_job: bool,
) -> ResumeDecision {
    // Filter by explicit scope if requested (F3-03: never fall back to another topic!)
    if let Some(scope_tid) = explicit_topic_scope {
        unfinished_sessions.retain(|s| s.topic_id == scope_tid);
    }

    // Priority 1: ADV-05 on (or explicit scope resume) & unfinished compatible non-global session
    if prefer_resume_adv05 || explicit_topic_scope.is_some() {
        unfinished_sessions.sort_by(|a, b| {
            b.last_interaction_at
                .cmp(&a.last_interaction_at)
                .then_with(|| b.interaction_seq.cmp(&a.interaction_seq))
                .then_with(|| a.session_id.cmp(&b.session_id))
        });
        if let Some(best) = unfinished_sessions.into_iter().find(|s| s.is_compatible) {
            return ResumeDecision {
                action: ResumeActionKind::ResumeSession,
                topic_id: Some(best.topic_id),
                session_id: Some(best.session_id),
                target_entity_id: None,
                mode: Some(best.mode),
            };
        }
    }

    let resolve_for_topic = |t: &TopicResumeCandidate| -> Option<ResumeDecision> {
        if let Some(ref lid) = t.next_lesson_id {
            return Some(ResumeDecision {
                action: ResumeActionKind::StartLesson,
                topic_id: Some(t.topic_id.clone()),
                session_id: None,
                target_entity_id: Some(lid.clone()),
                mode: Some("slide".into()),
            });
        }
        if let Some(ref ch_id) = t.next_summary_chapter_id {
            return Some(ResumeDecision {
                action: ResumeActionKind::StartSummary,
                topic_id: Some(t.topic_id.clone()),
                session_id: None,
                target_entity_id: Some(ch_id.clone()),
                mode: Some("summary".into()),
            });
        }
        if let Some(ref pm) = t.next_practice_mode {
            return Some(ResumeDecision {
                action: ResumeActionKind::StartPractice,
                topic_id: Some(t.topic_id.clone()),
                session_id: None,
                target_entity_id: None,
                mode: Some(pm.clone()),
            });
        }
        if t.has_total_review {
            return Some(ResumeDecision {
                action: ResumeActionKind::OpenTotalReview,
                topic_id: Some(t.topic_id.clone()),
                session_id: None,
                target_entity_id: None,
                mode: Some("total_review".into()),
            });
        }
        None
    };

    // Priority 2: explicit selected topic scope
    if let Some(scope_tid) = explicit_topic_scope {
        if let Some(t) = topics.iter().find(|t| t.topic_id == scope_tid) {
            if let Some(dec) = resolve_for_topic(t) {
                return dec;
            }
        }
        return ResumeDecision {
            action: ResumeActionKind::OpenLibraryOrTasks,
            topic_id: Some(scope_tid.to_string()),
            session_id: None,
            target_entity_id: None,
            mode: None,
        };
    }

    // Priority 3: most recent actual-access learnable topic
    let mut accessed: Vec<&TopicResumeCandidate> = topics
        .iter()
        .filter(|t| t.last_access_at.is_some() && (t.has_readable || t.has_eligible_practice))
        .collect();
    accessed.sort_by(|a, b| {
        b.last_access_at
            .cmp(&a.last_access_at)
            .then_with(|| b.interaction_seq.cmp(&a.interaction_seq))
            .then_with(|| a.topic_id.cmp(&b.topic_id))
    });
    for t in accessed {
        if let Some(dec) = resolve_for_topic(t) {
            return dec;
        }
    }

    // Priority 4 & 5: no history -> 1 learnable topic starts it, >1 opens UI-017 picker (DSH-T10)
    let learnable: Vec<&TopicResumeCandidate> = topics
        .iter()
        .filter(|t| t.has_readable || t.has_eligible_practice)
        .collect();
    if learnable.len() == 1 {
        if let Some(dec) = resolve_for_topic(learnable[0]) {
            return dec;
        }
    } else if learnable.len() > 1 {
        return ResumeDecision {
            action: ResumeActionKind::PickTopic,
            topic_id: None,
            session_id: None,
            target_entity_id: None,
            mode: None,
        };
    }

    // Priority 6 vs 7: source-only/processing vs empty library
    if has_any_active_topic_or_job {
        ResumeDecision {
            action: ResumeActionKind::OpenLibraryOrTasks,
            topic_id: None,
            session_id: None,
            target_entity_id: None,
            mode: None,
        }
    } else {
        ResumeDecision {
            action: ResumeActionKind::ImportFirst,
            topic_id: None,
            session_id: None,
            target_entity_id: None,
            mode: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f3_05_waiting_global_due_takes_priority_over_new_due() {
        let dec = resolve_daily_review(&DailyReviewInput {
            global_due_session_id: Some("sess-due".into()),
            global_due_ready_unique: 0,
            global_due_waiting_unique: 2,
            global_due_earliest_wait_ms: Some(1_700_000_600_000),
            library_due_count: 20,
            library_due_topic_count: 3,
            global_new_session_id: Some("sess-new".into()),
            global_new_remaining: 5,
            eligible_new_count: 10,
            global_extra_session_id: None,
            global_extra_remaining: 0,
            eligible_extra_count: 4,
            total_cards_in_library: 30,
            locked_cards_count: 0,
            suspended_cards_count: 0,
        });
        assert_eq!(dec.action, DailyReviewAction::ResumeDue);
        assert!(dec.waiting_only);
        assert_eq!(dec.session_id.as_deref(), Some("sess-due"));
    }

    #[test]
    fn f3_03_explicit_topic_never_falls_back_to_other_topic() {
        let topics = vec![TopicResumeCandidate {
            topic_id: "topic-b".into(),
            has_readable: true,
            has_eligible_practice: true,
            next_lesson_id: Some("les-b1".into()),
            next_summary_chapter_id: None,
            next_practice_mode: None,
            has_total_review: false,
            last_access_at: Some(100),
            interaction_seq: 1,
        }];
        let dec = resolve_resume(true, Some("topic-a"), vec![], &topics, true);
        assert_eq!(dec.action, ResumeActionKind::OpenLibraryOrTasks);
        assert_eq!(dec.topic_id.as_deref(), Some("topic-a"));
    }

    #[test]
    fn f3_26_recent_tie_breaks_by_seq_then_id() {
        let sorted = sort_recent_topics(
            vec![
                RecentAccessRow { topic_id: "t-b".into(), last_access_at: 500, interaction_seq: 10 },
                RecentAccessRow { topic_id: "t-a".into(), last_access_at: 500, interaction_seq: 10 },
                RecentAccessRow { topic_id: "t-c".into(), last_access_at: 500, interaction_seq: 12 },
            ],
            3,
        );
        let ids: Vec<&str> = sorted.iter().map(|r| r.topic_id.as_str()).collect();
        assert_eq!(ids, vec!["t-c", "t-a", "t-b"]);
    }
}
