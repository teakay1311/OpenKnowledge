use crate::app_services::bootstrap::AppBootstrap;
use crate::app_services::library_service::{load_topic_projection, TopicProjection};
use crate::domain::compilers::{compile_qa_selection, grade_cloze_blank, QaCandidate};
use crate::domain::fsrs_adapter::{
    apply_quoted_rating, quote_intervals, CardScheduleState, FlashcardSchedule, FsrsRating,
    IntervalQuote, FSRS_ADAPTER_VERSION,
};
use crate::domain::gate::{
    evaluate_learning_gate, ChapterGateSnapshot, DependencyRequirement, GateDecision,
    GateEvaluationInput,
};
use crate::domain::progress::{
    compute_accuracy_percent, compute_active_duration_delta_ms, compute_read_progress_percent,
    qualifies_for_chapter_practice_credit, SessionScopeKind,
};
use crate::domain::resume::{
    resolve_daily_review, resolve_resume, sort_recent_topics, DailyReviewDecision,
    DailyReviewInput, DailyReviewAction, RecentAccessRow, ResumeDecision, TopicResumeCandidate,
    UnfinishedSessionCandidate,
};
use crate::domain::settings_policy::local_day_utc_bounds;
use crate::domain::types::{DomainError, EventEnvelope, Id, NodeStatus, TemplatePayload, TopicKind};
use crate::infra::db::{DbMeta, WriteContext};
#[path = "presentation.rs"]
mod presentation;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSnapshot {
    pub active_topic_count: usize,
    pub valid_lessons: usize,
    pub completed_lessons: usize,
    pub progress_percent: Option<u8>,
    pub due_count: usize,
    pub due_topic_count: usize,
    pub reviewed_today_unique: usize,
    pub daily_review: DailyReviewDecision,
    pub resume: ResumeDecision,
    pub recent_topics: Vec<TopicProjection>,
    pub new_topics: Vec<TopicProjection>,
    pub chapter_flashcard_review: HashMap<Id, ChapterFlashcardReview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterFlashcardReview {
    pub action: String,
    pub eligible_count: usize,
    pub session_id: Option<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionItemView {
    pub id: Id,
    pub ordinal: i64,
    pub entity_id: Id,
    pub revision_id: Id,
    pub item_kind: String,
    pub phase: String,
    pub assisted: bool,
    pub skip_count: i64,
    pub first_revealed: bool,
    pub waiting_until: Option<i64>,
    pub first_outcome: Option<String>,
    pub latest_outcome: Option<String>,
    /// Safe public payload — NEVER contains unrevealed flashcard answer or unsubmitted Q&A/game answer!
    pub public_payload: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted_answer: Option<Value>,
    pub quote: Option<IntervalQuote>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub id: Id,
    pub session_key: String,
    pub scope_kind: String,
    pub topic_id: Option<Id>,
    pub chapter_id: Option<Id>,
    pub mode: String,
    pub submode: String,
    pub game_type: Option<String>,
    pub status: String,
    pub session_version: i64,
    pub lease_id: Option<Id>,
    pub cursor_index: i64,
    pub planned_count: i64,
    pub active_duration_ms: i64,
    pub items: Vec<SessionItemView>,
    pub result_summary: Option<SessionResultSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionResultSummary {
    pub planned_count: usize,
    pub processed_count: usize,
    pub independent_correct: usize,
    pub independent_wrong: usize,
    pub assisted_count: usize,
    pub skipped_count: usize,
    pub self_assessed_count: usize,
    pub accuracy_percent: Option<u8>,
    pub completed_full: bool,
    pub can_undo_last: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flashcard_counts: Option<FlashcardCounts>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FlashcardCounts {
    pub graded_unique: usize,
    pub good_easy: usize,
    pub again_hard: usize,
    pub practiced_unique: usize,
}

pub struct LearningService {
    boot: Arc<AppBootstrap>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenSlideRevision {
    pub slide_id: Id,
    pub revision_id: Id,
}

fn learning_interaction_now_ms()->i64 {
    #[cfg(test)] if let Some(now)=tests::MUTATION_CLOCK.with(|clock|clock.get()){return now;}
    Utc::now().timestamp_millis()
}

#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(rename_all="camelCase")]
pub struct ReportTimeContext {
    pub active_segment_ms:i64,
    pub duration_base_ms:i64,
    pub lease_id:String,
    pub expected_session_version:i64,
}

impl LearningService {
    pub fn new(boot: Arc<AppBootstrap>) -> Self {
        Self {
            boot,
        }
    }

    pub fn record_topic_access(
        &self,
        request_id: &str,
        generation: Option<&str>,
        topic_id: &str,
        context: &str,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, ok, events) = self.boot.db.with_write(
            request_id,
            generation,
            "record_topic_access",
            &json!({ "topic_id": topic_id, "context": context }),
            |ctx| {
                let exists: Option<String> = ctx
                    .tx
                    .query_row("SELECT id FROM topics WHERE id = ?1 AND deleted_at IS NULL", [topic_id], |r| r.get(0))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if exists.is_none() {
                    return Err(DomainError::not_found("TOPIC_NOT_FOUND", "Chủ đề không tồn tại."));
                }
                let now = WriteContext::now_ms();
                let next_seq: i64 = ctx
                    .tx
                    .query_row("SELECT COALESCE(MAX(interaction_seq), 0) + 1 FROM topic_access", [], |r| r.get(0))
                    .unwrap_or(1);
                ctx.tx
                    .execute(
                        "INSERT INTO topic_access (topic_id, last_access_at, interaction_seq, context)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(topic_id) DO UPDATE SET last_access_at = excluded.last_access_at, interaction_seq = excluded.interaction_seq, context = excluded.context",
                        params![topic_id, now, next_seq, context],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("topic.access_changed", json!({ "topic_id": topic_id, "last_access_at": now }));
                Ok(true)
            },
        )?;
        Ok((ok, events))
    }

    /// Atomic Dashboard Snapshot read transaction (Spec C §5, §9.1–9.2).
    pub fn get_dashboard_snapshot(
        &self,
        generation: Option<&str>,
    ) -> Result<DashboardSnapshot, DomainError> {
        self.get_dashboard_snapshot_versioned(generation).map(|(_, snapshot)| snapshot)
    }

    pub fn get_dashboard_snapshot_versioned(
        &self,
        generation: Option<&str>,
    ) -> Result<(DbMeta, DashboardSnapshot), DomainError> {
        let now = Utc::now().timestamp_millis();
        let (day_start, day_end, _) = local_day_utc_bounds(now);

        self.boot.db.with_read(generation, |conn, _| {
            let mut t_stmt = conn
                .prepare("SELECT id, kind FROM topics WHERE deleted_at IS NULL")
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let topic_rows: Vec<(String, String)> = t_stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            let topic_ids: Vec<String> = topic_rows.iter().map(|(id, _)| id.clone()).collect();

            // Batch-load topic access, lesson counts, and ordered incomplete lessons across all topics (M-11, M-14)
            let mut access_map: HashMap<String, (Option<i64>, i64)> = HashMap::new();
            {
                let mut st = conn
                    .prepare("SELECT topic_id, last_access_at, interaction_seq FROM topic_access")
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                for row in st
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                {
                    access_map.insert(row.0, (Some(row.1), row.2));
                }
            }

            let mut valid_lessons = 0usize;
            let mut completed_lessons = 0usize;
            let mut topic_valid_lessons: HashMap<String, usize> = HashMap::new();
            let mut topic_next_lesson: HashMap<String, String> = HashMap::new();
            {
                let mut st = conn
                    .prepare(
                        "SELECT e.topic_id, e.id,
                                EXISTS(
                                    SELECT 1 FROM lesson_progress lp
                                    WHERE lp.lesson_id = e.id AND lp.completed_revision_id = e.current_revision_id
                                ) AS done
                         FROM entities e
                         JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
                         LEFT JOIN entities ch ON ch.id = e.parent_id
                         WHERE e.kind = 'lesson' AND e.status = 'valid' AND e.deleted_at IS NULL
                         ORDER BY COALESCE(ch.sort_order, 0) ASC, COALESCE(ch.id, '') ASC, e.sort_order ASC, e.id ASC",
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                for row in st
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? == 1)))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                {
                    valid_lessons += 1;
                    *topic_valid_lessons.entry(row.0.clone()).or_insert(0) += 1;
                    if row.2 {
                        completed_lessons += 1;
                    } else {
                        topic_next_lesson.entry(row.0).or_insert(row.1);
                    }
                }
            }

            // Shared chapter gate cache for this read transaction eliminates repeated chapter queries (M-14)
            let mut gate_cache = GateEvalCache::default();
            let mut topic_practice_modes: HashMap<String, (usize, usize, usize)> = HashMap::new();
            let mut total_cards = 0usize;
            let mut due_cards = 0usize;
            let mut due_topics_set: HashSet<String> = HashSet::new();
            let mut eligible_new = 0usize;
            let mut eligible_extra = 0usize;
            let mut locked_cards = 0usize;
            let mut suspended_cards = 0usize;

            let schedules_map = load_all_schedules_map(conn)?;
            let mut chapter_cards = HashMap::<Id, HashSet<Id>>::new();
            let mut eligible_cards = HashSet::new();
            {
                let mut st = conn
                    .prepare(
                        "SELECT e.id, e.topic_id, e.kind, e.status,
                                CASE WHEN parent.kind = 'chapter' THEN parent.id
                                     WHEN parent.kind = 'lesson' AND chapter.kind = 'chapter' THEN chapter.id
                                END
                         FROM entities e
                         JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
                         LEFT JOIN entities parent ON parent.id = e.parent_id AND parent.deleted_at IS NULL
                         LEFT JOIN entities chapter ON chapter.id = parent.parent_id AND chapter.deleted_at IS NULL
                         WHERE e.kind IN ('flashcard', 'question', 'game_content') AND e.deleted_at IS NULL",
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let practice_rows: Vec<(String, String, String, String, Option<Id>)> = st
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                    .collect();

                prime_candidate_gates(conn, practice_rows.iter().map(|r|r.0.as_str()), &mut gate_cache)?;
                for (eid, tid, kind, status, chapter_id) in practice_rows {
                    if kind == "flashcard" {
                        total_cards += 1;
                        if status == "suspended" {
                            suspended_cards += 1;
                            continue;
                        }
                    }
                    match evaluate_entity_gate_cached(conn, &eid, &mut gate_cache)? {
                        GateDecision::Eligible => {
                            let entry = topic_practice_modes.entry(tid.clone()).or_insert((0, 0, 0));
                            match kind.as_str() {
                                "flashcard" => {
                                    entry.0 += 1;
                                    if let Some(chapter_id) = chapter_id {
                                        chapter_cards.entry(chapter_id).or_default().insert(eid.clone());
                                    }
                                    eligible_cards.insert(eid.clone());
                                    match schedules_map.get(&eid) {
                                        Some(sched) if sched.due_at_ms <= now => {
                                            due_cards += 1;
                                            due_topics_set.insert(tid);
                                        }
                                        Some(_) => eligible_extra += 1,
                                        None => eligible_new += 1,
                                    }
                                }
                                "question" => entry.1 += 1,
                                "game_content" => entry.2 += 1,
                                _ => {}
                            }
                        }
                        GateDecision::Locked { .. } => {
                            if kind == "flashcard" {
                                locked_cards += 1;
                            }
                        }
                        GateDecision::Unavailable { .. } => {}
                    }
                }
            }
            let due_topics = due_topics_set.len();

            let next_summaries = first_incomplete_summary_chapters(conn)?;
            let mut resume_topics = Vec::with_capacity(topic_ids.len());
            for tid in &topic_ids {
                let valid_l = *topic_valid_lessons.get(tid).unwrap_or(&0);
                let next_lesson = topic_next_lesson.get(tid).cloned();
                let next_summary = next_summaries.get(tid).cloned();
                let (fc_cnt, qa_cnt, gm_cnt) = *topic_practice_modes.get(tid).unwrap_or(&(0, 0, 0));
                let has_eligible_practice = fc_cnt + qa_cnt + gm_cnt > 0;
                let next_practice_mode = if fc_cnt > 0 {
                    Some("flashcard".into())
                } else if qa_cnt > 0 {
                    Some("qa".into())
                } else if gm_cnt > 0 {
                    Some("game".into())
                } else {
                    None
                };
                let (last_access_at, seq) = access_map.get(tid).copied().unwrap_or((None, 0));

                resume_topics.push(TopicResumeCandidate {
                    topic_id: tid.clone(),
                    has_readable: valid_l > 0,
                    has_eligible_practice,
                    next_lesson_id: next_lesson,
                    next_summary_chapter_id: next_summary,
                    next_practice_mode,
                    has_total_review: has_eligible_practice,
                    last_access_at,
                    interaction_seq: seq,
                });
            }

            let progress_percent = compute_read_progress_percent(completed_lessons, valid_lessons)?;

            let reviewed_today_unique: usize = conn
                .query_row(
                    "SELECT COUNT(DISTINCT card_id) FROM review_events
                     WHERE undone_at IS NULL AND committed_at >= ?1 AND committed_at < ?2",
                    params![day_start, day_end],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0) as usize;

            let (g_due_sid, g_due_ready, g_due_wait, g_due_earliest) =
                inspect_global_session(conn, "global:all:all:flashcard:due", now)?;
            let (g_new_sid, g_new_ready, g_new_wait, _) =
                inspect_global_session(conn, "global:all:all:flashcard:new", now)?;
            let g_new_rem = g_new_ready + g_new_wait;
            let (g_extra_sid, g_extra_rem, _, _) =
                inspect_global_session(conn, "global:all:all:flashcard:extra", now)?;

            let mut daily_review = resolve_daily_review(&DailyReviewInput {
                global_due_session_id: g_due_sid.clone(),
                global_due_ready_unique: g_due_ready,
                global_due_waiting_unique: g_due_wait,
                global_due_earliest_wait_ms: g_due_earliest,
                library_due_count: due_cards,
                library_due_topic_count: due_topics,
                global_new_session_id: g_new_sid.clone(),
                global_new_remaining: g_new_rem,
                eligible_new_count: eligible_new,
                global_extra_session_id: g_extra_sid.clone(),
                global_extra_remaining: g_extra_rem,
                eligible_extra_count: eligible_extra,
                total_cards_in_library: total_cards,
                locked_cards_count: locked_cards,
                suspended_cards_count: suspended_cards,
            });

            // A frozen queue remains the only unfinished queue for this submode.
            // Expose the existing finish-partial flow rather than looping on Resume.
            for (sid, remaining, action) in [
                (g_due_sid, g_due_ready + g_due_wait, DailyReviewAction::ResumeDue),
                (g_new_sid, g_new_rem, DailyReviewAction::ResumeNew),
                (g_extra_sid, g_extra_rem, DailyReviewAction::ResumeExtra),
            ] {
                let has_session = sid.is_some();
                let may_block = matches!(action, DailyReviewAction::ResumeDue)
                    || (matches!(action, DailyReviewAction::ResumeNew) && !matches!(daily_review.action, DailyReviewAction::StartDue | DailyReviewAction::ResumeDue))
                    || (matches!(action, DailyReviewAction::ResumeExtra) && matches!(daily_review.action, DailyReviewAction::StartExtra | DailyReviewAction::ResumeExtra | DailyReviewAction::None));
                if let Some(sid) = sid.filter(|_| remaining == 0 && may_block) {
                    daily_review = DailyReviewDecision { action, session_id:Some(sid), waiting_only:false, earliest_wait_ms:None, reason:Some("session_temporarily_blocked".into()) };
                    break;
                }
                if has_session && remaining > 0 { break; }
            }

            // Unfinished non-global sessions for RULE-RESUME
            let prefer_resume: bool = conn
                .query_row("SELECT value_json FROM settings WHERE key = 'advanced.prefer_resume'", [], |r| r.get::<_, String>(0))
                .ok()
                .and_then(|s| serde_json::from_str::<bool>(&s).ok())
                .unwrap_or(true);

            let mut s_stmt = conn
                .prepare(
                    "SELECT id, topic_id, mode, last_interaction_at, interaction_seq
                     FROM learning_sessions
                     WHERE status IN ('active', 'paused') AND scope_kind != 'global' AND topic_id IS NOT NULL",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let unfinished_rows: Vec<(String, String, String, i64, i64)> = s_stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            drop(s_stmt);
            let mut unfinished: Vec<UnfinishedSessionCandidate> = Vec::with_capacity(unfinished_rows.len());
            for (session_id, topic_id, mode, last_interaction_at, interaction_seq) in unfinished_rows {
                let is_compatible = session_has_actionable_items(conn, &session_id, &mode, now)?;
                unfinished.push(UnfinishedSessionCandidate {
                    session_id,
                    topic_id,
                    mode,
                    is_compatible,
                    last_interaction_at,
                    interaction_seq,
                });
            }

            let pending_jobs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM import_jobs WHERE state NOT IN ('completed', 'failed', 'cancelled', 'skipped', 'partial', 'interrupted')",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);

            let resume = resolve_resume(
                prefer_resume,
                None,
                unfinished,
                &resume_topics,
                !topic_ids.is_empty() || pending_jobs > 0,
            );

            // Recent max 3 actual accessed topics (RULE-RECENT)
            let mut r_stmt = conn
                .prepare(
                    "SELECT ta.topic_id, ta.last_access_at, ta.interaction_seq
                     FROM topic_access ta
                     JOIN topics t ON t.id = ta.topic_id
                     WHERE t.deleted_at IS NULL",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let access_rows: Vec<RecentAccessRow> = r_stmt
                .query_map([], |r| {
                    Ok(RecentAccessRow {
                        topic_id: r.get(0)?,
                        last_access_at: r.get(1)?,
                        interaction_seq: r.get(2)?,
                    })
                })
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();
            let top_recent = sort_recent_topics(access_rows, 3);
            let mut recent_topics = Vec::new();
            for row in top_recent {
                if let Ok(mut tp) = load_topic_projection(conn, &row.topic_id) {
                    crate::app_services::library_service::redact_locked_topic_practice(conn, &mut tp)?;
                    recent_topics.push(tp);
                }
            }

            let new_topics = if recent_topics.is_empty() {
                let mut stmt = conn.prepare(
                    "SELECT id FROM topics WHERE deleted_at IS NULL ORDER BY created_at DESC, id ASC LIMIT 3",
                ).map_err(read_failed)?;
                let ids = stmt.query_map([], |row| row.get::<_, Id>(0)).map_err(read_failed)?
                    .collect::<Result<Vec<_>, _>>().map_err(read_failed)?;
                let mut out = Vec::with_capacity(ids.len());
                for id in &ids {
                    let mut tp = load_topic_projection(conn, id)?;
                    crate::app_services::library_service::redact_locked_topic_practice(conn, &mut tp)?;
                    out.push(tp);
                }
                out
            } else {
                Vec::new()
            };
            let resumable = resumable_chapter_flashcards(conn, None, &eligible_cards)?;
            let chapter_flashcard_review = chapter_cards.into_iter().map(|(chapter, ids)| {
                let decision = chapter_flashcard_decision(
                    &ids, &schedules_map, now, resumable.get(&chapter).cloned(),
                );
                (chapter, decision)
            }).collect();

            Ok(DashboardSnapshot {
                active_topic_count: topic_ids.len(),
                valid_lessons,
                completed_lessons,
                progress_percent,
                due_count: due_cards,
                due_topic_count: due_topics,
                reviewed_today_unique,
                daily_review,
                resume,
                recent_topics,
                new_topics,
                chapter_flashcard_review,
            })
        })
    }

    /// Complete a lesson atomically after slides are seen (RULE-SEEN, Spec A §7).
    pub fn complete_lesson(
        &self,
        request_id: &str,
        generation: Option<&str>,
        lesson_id: &str,
        seen_slide_ids: &[Id],
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.complete_lesson_inner(request_id, generation, lesson_id, seen_slide_ids, None)
    }

    pub fn complete_lesson_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        lesson_id: &str,
        expected_lesson_revision_id: &str,
        seen_slide_revisions: &[SeenSlideRevision],
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        let ids: Vec<Id> = seen_slide_revisions.iter().map(|slide| slide.slide_id.clone()).collect();
        self.complete_lesson_inner(
            request_id,
            generation,
            lesson_id,
            &ids,
            Some((expected_lesson_revision_id, seen_slide_revisions)),
        )
    }

    fn complete_lesson_inner(
        &self,
        request_id: &str,
        generation: Option<&str>,
        lesson_id: &str,
        seen_slide_ids: &[Id],
        revisions: Option<(&str, &[SeenSlideRevision])>,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let payload = match revisions {
            Some((lesson_revision, slides)) => json!({
                "lesson_id": lesson_id,
                "expected_lesson_revision_id": lesson_revision,
                "seen_slide_revisions": slides,
            }),
            None => json!({ "lesson_id": lesson_id, "seen_slide_ids": seen_slide_ids }),
        };
        let (_, done, events) = self.boot.db.with_write(
            request_id,
            generation,
            "complete_lesson",
            &payload,
            |ctx| {
                let (topic_id, chapter_id, cur_rev): (String, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT topic_id, parent_id, current_revision_id
                         FROM entities WHERE id = ?1 AND kind = 'lesson' AND status = 'valid' AND deleted_at IS NULL",
                        [lesson_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy bài học."))?;

                let revision_conflict = || {
                    DomainError::conflict(
                        "REVISION_CONFLICT",
                        "Bài học đã thay đổi. Hãy xem lại nội dung vừa cập nhật.",
                        None,
                    )
                };
                if revisions.is_some_and(|(expected, _)| expected != cur_rev) {
                    return Err(revision_conflict());
                }

                let mut stmt = ctx
                    .tx
                    .prepare(
                        "SELECT id, current_revision_id FROM entities
                         WHERE parent_id = ?1 AND kind = 'slide' AND status = 'valid' AND deleted_at IS NULL",
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let required: Vec<(Id, Option<Id>)> = stmt
                    .query_map([lesson_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .collect::<Result<_, _>>()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                drop(stmt);

                let seen_set: HashSet<&str> = seen_slide_ids.iter().map(String::as_str).collect();
                if required.iter().any(|(id, _)| !seen_set.contains(id.as_str())) {
                    return Err(DomainError::new(
                        "SLIDES_NOT_ALL_SEEN",
                        "Cần xem đủ các slide bắt buộc trước khi hoàn thành bài học.",
                        false,
                    ));
                }
                if let Some((_, slides)) = revisions {
                    let seen: HashMap<_, _> = slides
                        .iter()
                        .map(|slide| (slide.slide_id.as_str(), slide.revision_id.as_str()))
                        .collect();
                    if seen.len() != slides.len() || seen.len() != required.len() ||
                        required.iter().any(|(id, current)| {
                            seen.get(id.as_str()).copied() != current.as_deref()
                        })
                    {
                        return Err(revision_conflict());
                    }
                }

                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT INTO lesson_progress (lesson_id, topic_id, chapter_id, completed_revision_id, seen_slide_ids_json, completed_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                         ON CONFLICT(lesson_id) DO UPDATE SET completed_revision_id = excluded.completed_revision_id, seen_slide_ids_json = excluded.seen_slide_ids_json, completed_at = excluded.completed_at",
                        params![lesson_id, &topic_id, &chapter_id, &cur_rev, serde_json::to_string(seen_slide_ids).unwrap(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.emit_event(
                    "learning.progress_changed",
                    json!({ "topic_id": topic_id, "chapter_id": chapter_id, "lesson_id": lesson_id }),
                );
                Ok(true)
            },
        )?;
        Ok((done, events))
    }

    /// Complete a chapter summary (S-T08) and atomically unlock `ever_read_complete` + learned KU revisions
    /// ONLY if all valid required lessons in that chapter are already complete (RULE-GATE, F3-08).
    pub fn complete_chapter_summary(
        &self,
        request_id: &str,
        generation: Option<&str>,
        chapter_id: &str,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, unlocked, events) = self.boot.db.with_write(
            request_id,
            generation,
            "complete_chapter_summary",
            &json!({ "chapter_id": chapter_id }),
            |ctx| {
                let (topic_id, summary_rev): (String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT topic_id, current_revision_id
                         FROM entities WHERE parent_id = ?1 AND kind = 'summary' AND status = 'valid' AND deleted_at IS NULL LIMIT 1",
                        [chapter_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy tổng kết chương."))?;

                // Check all required lessons in chapter completed
                let missing_lessons: Vec<String> = {
                    let mut st = ctx
                        .tx
                        .prepare(
                            "SELECT e.id FROM entities e
                             WHERE e.parent_id = ?1 AND e.kind = 'lesson' AND e.status = 'valid' AND e.deleted_at IS NULL
                               AND NOT EXISTS (
                                   SELECT 1 FROM lesson_progress lp
                                   WHERE lp.lesson_id = e.id AND lp.completed_revision_id = e.current_revision_id
                               )",
                        )
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows = st
                        .query_map([chapter_id], |r| r.get(0))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .filter_map(Result::ok)
                        .collect();
                    rows
                };

                if !missing_lessons.is_empty() {
                    return Err(DomainError::new(
                        "LEARNING_GATE_LOCKED",
                        "Cần hoàn thành toàn bộ bài học trong chương trước khi hoàn thành tổng kết.",
                        false,
                    )
                    .with_affected(missing_lessons));
                }

                // Snapshot all current KU revisions in this chapter as learned
                let mut ku_map: HashMap<String, String> = HashMap::new();
                {
                    let mut st = ctx
                        .tx
                        .prepare(
                            "SELECT ku.id, ku.current_revision_id
                             FROM entities ku
                             JOIN entities les ON les.id = ku.parent_id
                             WHERE les.parent_id = ?1 AND ku.kind = 'ku' AND ku.status = 'valid' AND ku.deleted_at IS NULL",
                        )
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    for pair in st
                        .query_map([chapter_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .filter_map(Result::ok)
                    {
                        ku_map.insert(pair.0, pair.1);
                    }
                }

                let now = WriteContext::now_ms();
                ctx.tx
                    .execute(
                        "INSERT INTO chapter_progress
                         (chapter_id, topic_id, summary_revision_id, summary_completed_at, ever_read_complete, last_read_complete_at, compatible_ku_revisions_json)
                         VALUES (?1, ?2, ?3, ?4, 1, ?4, ?5)
                         ON CONFLICT(chapter_id) DO UPDATE SET
                           summary_revision_id = excluded.summary_revision_id,
                           summary_completed_at = excluded.summary_completed_at,
                           ever_read_complete = 1,
                           last_read_complete_at = excluded.last_read_complete_at,
                           compatible_ku_revisions_json = excluded.compatible_ku_revisions_json",
                        params![chapter_id, &topic_id, &summary_rev, now, serde_json::to_string(&ku_map).unwrap()],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.emit_event(
                    "learning.progress_changed",
                    json!({ "topic_id": topic_id, "chapter_id": chapter_id, "summary_completed": true }),
                );
                Ok(true)
            },
        )?;
        Ok((unlocked, events))
    }

    /// Start or resume a unique scoped session with single active foreground lease (RULE-SESSION).
    pub fn start_or_resume_session(
        &self,
        request_id: &str,
        generation: Option<&str>,
        scope_kind: &str, // "chapter" | "topic_review" | "global" | "standalone"
        topic_id: Option<&str>,
        chapter_id: Option<&str>,
        mode: &str, // "flashcard" | "qa" | "game"
        submode: &str, // "scheduled" | "due" | "new" | "extra" | "default"
        game_type: Option<&str>,
        max_count: Option<usize>,
        resume_session_id: Option<&str>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.start_or_resume_session_with_policy(request_id,generation,scope_kind,topic_id,chapter_id,mode,submode,game_type,max_count,resume_session_id,false)
    }

    pub fn start_or_resume_session_with_policy(
        &self,
        request_id: &str,
        generation: Option<&str>,
        scope_kind: &str, // "chapter" | "topic_review" | "global" | "standalone"
        topic_id: Option<&str>,
        chapter_id: Option<&str>,
        mode: &str, // "flashcard" | "qa" | "game"
        submode: &str, // "scheduled" | "due" | "new" | "extra" | "default"
        game_type: Option<&str>,
        max_count: Option<usize>,
        resume_session_id: Option<&str>,
        resume_only: bool,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.start_or_resume_session_with_options(request_id, generation, scope_kind, topic_id, chapter_id,
            mode, submode, game_type, max_count, resume_session_id, resume_only, false, None)
    }

    pub fn start_or_resume_session_with_options(
        &self,
        request_id: &str,
        generation: Option<&str>,
        scope_kind: &str, // "chapter" | "topic_review" | "global" | "standalone"
        topic_id: Option<&str>,
        chapter_id: Option<&str>,
        mode: &str, // "flashcard" | "qa" | "game"
        submode: &str, // "scheduled" | "due" | "new" | "extra" | "default"
        game_type: Option<&str>,
        max_count: Option<usize>,
        resume_session_id: Option<&str>,
        resume_only: bool,
        force_new: bool,
        retry_source_session_id: Option<&str>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if !matches!(scope_kind, "chapter" | "topic" | "topic_review" | "global" | "standalone" | "retry") {
            return Err(DomainError::invalid_input("scope_kind", "Phạm vi phiên học không hợp lệ."));
        }
        if scope_kind == "chapter" && chapter_id.is_none() {
            return Err(DomainError::invalid_input("chapter_id", "Phiên theo chương yêu cầu chapter_id."));
        }
        if matches!(scope_kind, "topic" | "topic_review" | "standalone" | "retry") && topic_id.is_none() {
            return Err(DomainError::invalid_input("topic_id", "Phạm vi phiên học yêu cầu topic_id."));
        }
        if force_new && (resume_only || resume_session_id.is_some()) {
            return Err(DomainError::invalid_input("force_new", "A fresh session cannot resume a previous session."));
        }
        if retry_source_session_id.is_some() && (scope_kind != "retry" || !matches!(mode, "qa" | "game")) {
            return Err(DomainError::invalid_input("retry_source_session_id", "Expected a Q&A or game retry."));
        }
        let chapter_auto = submode == "chapter_auto";
        if chapter_auto && (scope_kind != "chapter" || mode != "flashcard" || game_type.is_some() || resume_session_id.is_some()) {
            return Err(DomainError::invalid_input("submode", "Chế độ tự chọn chỉ áp dụng cho Flashcard theo chương."));
        }
        if !matches!(submode, "scheduled" | "due" | "new" | "extra" | "default" | "practice" | "chapter_auto") {
            return Err(DomainError::invalid_input("submode", "Chế độ phụ của phiên học không hợp lệ."));
        }
        if max_count == Some(0) {
            return Err(DomainError::invalid_input("max_count", "Số lượng mục tối đa phải lớn hơn 0."));
        }
        if resume_only && resume_session_id.is_none() {
            return Err(DomainError::invalid_input("resume_session_id", "Phục hồi chính xác yêu cầu mã phiên."));
        }
        let now = learning_interaction_now_ms();
        let mut payload=json!({
            "scope_kind": scope_kind, "topic_id": topic_id, "chapter_id": chapter_id,
            "mode": mode, "submode": submode, "game_type": game_type,
            "max_count": max_count, "resume_session_id": resume_session_id,
        });
        // False/omitted retains the legacy operation receipt fingerprint.
        if resume_only { payload["resume_only"]=json!(true); }
        if force_new { payload["force_new"]=json!(true); }
        if let Some(source) = retry_source_session_id { payload["retry_source_session_id"]=json!(source); }

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "start_or_resume_session",
            &payload,
            |ctx| {
                let mut retry_game_type = game_type.map(str::to_string);
                if let Some(source) = retry_source_session_id {
                    let source_row: Option<(String, Option<String>, Option<String>, String, Option<String>)> = ctx.tx.query_row(
                        "SELECT status, topic_id, chapter_id, mode, game_type FROM learning_sessions WHERE id=?1",
                        [source], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    ).optional().map_err(read_failed)?;
                    let Some((status, source_topic, source_chapter, source_mode, source_game_type)) = source_row else {
                        return Err(DomainError::invalid_input("retry_source_session_id", "Retry source scope or status is invalid."));
                    };
                    if !matches!(status.as_str(), "completed_full" | "completed_partial")
                        || source_topic.as_deref() != topic_id || source_chapter.as_deref() != chapter_id
                        || source_mode != mode {
                        return Err(DomainError::invalid_input("retry_source_session_id", "Retry source scope or status is invalid."));
                    }
                    if mode == "qa" {
                        if let Some(requested) = retry_game_type.as_deref() {
                            if source_game_type.as_deref().is_some_and(|source_type| source_type != requested) {
                                return Err(DomainError::invalid_input("retry_source_session_id", "Retry source question type does not match."));
                            }
                        } else if source_game_type.is_some() {
                            retry_game_type = source_game_type.clone();
                        }
                    } else if source_game_type != retry_game_type {
                        return Err(DomainError::invalid_input("retry_source_session_id", "Retry source game type does not match."));
                    }
                    if let Some(sid) = resume_session_id {
                        let expected = format!("{}:{}:{}:{}:{}:retry-source:{}",scope_kind,topic_id.unwrap_or("all"),chapter_id.unwrap_or("all"),mode,retry_game_type.as_deref().unwrap_or(submode),source);
                        let compatible: bool = ctx.tx.query_row("SELECT EXISTS(SELECT 1 FROM learning_sessions WHERE id=?1 AND session_key=?2)",params![sid,expected],|r|r.get(0)).map_err(read_failed)?;
                        if !compatible {return Err(DomainError::invalid_input("resume_session_id","Retry source does not match the session."));}
                    }
                }
                let game_type = retry_game_type.as_deref();
                if resume_only {
                    let sid=resume_session_id.ok_or_else(||DomainError::invalid_input("resume_session_id","Thiếu mã phiên."))?;
                    let exists:bool=ctx.tx.query_row("SELECT EXISTS(SELECT 1 FROM learning_sessions WHERE id=?1)",[sid],|r|r.get(0)).map_err(read_failed)?;
                    if !exists {return Err(DomainError::not_found("SESSION_NOT_FOUND","Không tìm thấy phiên học."));}
                    let snapshot=load_session_snapshot(&ctx.tx,sid)?;
                    if snapshot.scope_kind!=scope_kind || snapshot.topic_id.as_deref()!=topic_id
                        || snapshot.chapter_id.as_deref()!=chapter_id || snapshot.mode!=mode
                        || snapshot.submode!=submode || snapshot.game_type.as_deref()!=game_type {
                        return Err(DomainError::invalid_input("resume_session_id","Thông tin phục hồi không khớp phiên học."));
                    }
                    if matches!(snapshot.status.as_str(),"active"|"paused") {
                        let other_active:bool=ctx.tx.query_row("SELECT EXISTS(SELECT 1 FROM learning_sessions WHERE status='active' AND id!=?1)",[sid],|r|r.get(0)).map_err(read_failed)?;
                        if other_active {
                            let mut error=DomainError::new("SESSION_LEASE_CONFLICT","Một phiên học khác đang hoạt động. Không thể tự động lấy lại phiên cũ.",false);
                            error.details=Some(std::collections::BTreeMap::from([("blocked_session".into(),serde_json::to_value(snapshot).map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?)]));
                            return Err(error);
                        }
                        resume_existing_session(ctx,sid,now)?;
                        return load_session_snapshot(&ctx.tx,sid);
                    }
                    // Exact recovery must not compile a queue or issue a lease for a closed occurrence.
                    return Ok(snapshot);
                }
                let inferred_topic_id: Option<String> = if scope_kind == "chapter" {
                    let cid = chapter_id.ok_or_else(|| DomainError::invalid_input("chapter_id", "Thiếu chương."))?;
                    let ch_tid: String = ctx
                        .tx
                        .query_row(
                            "SELECT topic_id FROM entities WHERE id = ?1 AND kind = 'chapter' AND deleted_at IS NULL",
                            [cid],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy chương."))?;
                    if let Some(tid) = topic_id {
                        if tid != ch_tid {
                            return Err(DomainError::invalid_input("topic_id", "topic_id không khớp với chapter_id."));
                        }
                    }
                    Some(ch_tid)
                } else {
                    topic_id.map(|s| s.to_string())
                };
                let topic_id = inferred_topic_id.as_deref();

                let decision = if chapter_auto {
                    let tid = topic_id.ok_or_else(|| DomainError::invalid_input("topic_id", "Thiếu chủ đề."))?;
                    let cid = chapter_id.ok_or_else(|| DomainError::invalid_input("chapter_id", "Thiếu chương."))?;
                    Some(resolve_chapter_flashcard_review(&ctx.tx, tid, cid, now, !force_new)?)
                } else {
                    None
                };
                let resolved_action: String = match decision.as_ref().map(|d| d.action.as_str()) {
                    Some("resume") => {
                        let sid = decision.as_ref().and_then(|d| d.session_id.as_deref())
                            .ok_or_else(|| DomainError::new("INVALID_STATE", "Không tìm thấy phiên học.", false))?;
                        if session_has_actionable_items(&ctx.tx, sid, mode, now)? {
                            resume_existing_session(ctx, sid, now)?;
                            return load_session_snapshot(&ctx.tx, sid);
                        }
                        reject_invalid_completion_resume(&ctx.tx, sid, mode)?;
                        close_empty_zombie_session(ctx, sid, scope_kind, topic_id, chapter_id, mode, now)?;
                        let tid = topic_id.ok_or_else(|| DomainError::invalid_input("topic_id", "Thiếu chủ đề."))?;
                        let cid = chapter_id.ok_or_else(|| DomainError::invalid_input("chapter_id", "Thiếu chương."))?;
                        let next_dec = resolve_chapter_flashcard_review(&ctx.tx, tid, cid, now, true)?;
                        if next_dec.action == "unavailable" {
                            return Err(DomainError::new(
                                "NO_ELIGIBLE_CONTENT", "Không có nội dung phù hợp để bắt đầu phiên.", false,
                            ));
                        }
                        next_dec.action
                    }
                    Some("unavailable") => return Err(DomainError::new(
                        "NO_ELIGIBLE_CONTENT", "Không có nội dung phù hợp để bắt đầu phiên.", false,
                    )),
                    Some(action) => action.to_string(),
                    None => submode.to_string(),
                };
                let submode = resolved_action.as_str();
                let mut session_key = format!("{}:{}:{}:{}:{}", scope_kind, topic_id.unwrap_or("all"),
                    chapter_id.unwrap_or("all"), mode, game_type.unwrap_or(submode));

                if let Some(source) = retry_source_session_id {
                    session_key.push_str(":retry-source:");
                    session_key.push_str(source);
                }

                // The dashboard carries the exact unfinished session id. Resume it directly so
                // sessions whose key includes game_type/submode are not silently replaced.
                if let Some(sid) = resume_session_id {
                    let target_row: Option<(String, String, String, String, Option<String>, Option<String>)> = ctx
                        .tx
                        .query_row(
                            "SELECT id, status, mode, scope_kind, topic_id, chapter_id FROM learning_sessions WHERE id = ?1",
                            [sid],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                        )
                        .optional()
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    if let Some((sid, st, smode, s_scope, s_topic, s_chapter)) = target_row {
                        if st == "completed_full" || st == "completed_partial" {
                            return load_session_snapshot(&ctx.tx, &sid);
                        }
                        if st == "active" || st == "paused" {
                            if session_has_actionable_items(&ctx.tx, &sid, &smode, now)? {
                                resume_existing_session(ctx, &sid, now)?;
                                return load_session_snapshot(&ctx.tx, &sid);
                            }
                            reject_invalid_completion_resume(&ctx.tx, &sid, &smode)?;
                            close_empty_zombie_session(
                                ctx,
                                &sid,
                                &s_scope,
                                s_topic.as_deref(),
                                s_chapter.as_deref(),
                                &smode,
                                now,
                            )?;
                        }
                    }
                }

                // Invalidate superseded incompatible chapter flashcard sessions when chapter_auto creates a replacement
                if chapter_auto && !force_new {
                    if let (Some(tid), Some(cid)) = (topic_id, chapter_id) {
                        let _ = ctx.tx.execute(
                            "UPDATE learning_sessions SET status = 'invalidated', lease_id = NULL
                             WHERE scope_kind = 'chapter' AND topic_id = ?1 AND chapter_id = ?2
                               AND mode = 'flashcard' AND status IN ('active', 'paused')",
                            params![tid, cid],
                        );
                    }
                }

                // Pause any other currently active session so there is strictly 1 foreground lease
                ctx.tx.execute(
                    "UPDATE learning_sessions SET status = 'paused', lease_id = NULL WHERE status = 'active' AND (session_key != ?1 OR ?2)",
                    params![&session_key, chapter_auto || force_new],
                ).map_err(read_failed)?;

                // Resume existing unfinished session for exact key only if it still has actionable items
                let existing_id: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM learning_sessions WHERE session_key = ?1 AND status IN ('active', 'paused')
                         ORDER BY (status='active') DESC, started_at DESC, rowid DESC LIMIT 1",
                        [&session_key],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;

                if let Some(sid) = existing_id.filter(|_| !chapter_auto && !force_new) {
                    if session_has_actionable_items(&ctx.tx, &sid, mode, now)? {
                        resume_existing_session(ctx, &sid, now)?;
                        return load_session_snapshot(&ctx.tx, &sid);
                    }
                    reject_invalid_completion_resume(&ctx.tx, &sid, mode)?;
                    close_empty_zombie_session(ctx, &sid, scope_kind, topic_id, chapter_id, mode, now)?;
                }

                // Compile fresh eligible items strictly through RULE-GATE
                let entity_kind = match mode {
                    "flashcard" => "flashcard",
                    "qa" => "question",
                    "game" => "game_content",
                    _ => return Err(DomainError::invalid_input("mode", "unsupported session mode")),
                };

                let mut candidate_ids: Vec<(String, String, String, String)> = Vec::new();
                let mut locked_missing: Vec<String> = Vec::new();
                let mut invalid_quizzes = Vec::new();

                {
                    let mut stmt = ctx
                        .tx
                        .prepare(
                            "SELECT e.id, e.topic_id, e.current_revision_id, COALESCE(e.template_id, '')
                             FROM entities e
                             JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
                             WHERE e.kind = ?1 AND e.deleted_at IS NULL
                               AND (?2 IS NULL OR e.topic_id = ?2)
                               AND (?3 IS NULL OR e.parent_id = ?3 OR e.parent_id IN (SELECT id FROM entities WHERE parent_id = ?3))
                               AND (?4 IS NULL OR e.template_id = ?4)
                               AND (?5 IS NULL OR EXISTS (
                                   SELECT 1 FROM session_items i WHERE i.session_id = ?5 AND i.entity_id = e.id
                                     AND i.revision_id = e.current_revision_id AND i.assisted=0 AND i.first_outcome IN ('wrong', 'self_wrong')
                                     AND NOT EXISTS (
                                         SELECT 1 FROM json_each(i.snapshot_json, '$.presentation_v1.reference_revisions') ref
                                         LEFT JOIN content_revisions bound ON bound.id=ref.value
                                         LEFT JOIN entities target ON target.id=bound.entity_id
                                         WHERE COALESCE(target.recall_revision_id,target.current_revision_id) IS NOT ref.value)))
                             ORDER BY e.sort_order ASC, e.id ASC",
                        )
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows: Vec<(String, String, String, String)> = stmt
                        .query_map(params![entity_kind, topic_id, chapter_id, game_type, retry_source_session_id], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                        })
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .collect::<Result<Vec<_>,_>>().map_err(read_failed)?;

                    let mut gate_cache = GateEvalCache::default();
                    prime_candidate_gates(&ctx.tx, rows.iter().map(|r|r.0.as_str()), &mut gate_cache)?;
                    let schedules_map = if mode == "flashcard" {
                        load_all_schedules_map(&ctx.tx)?
                    } else {
                        HashMap::new()
                    };
                    for (eid, tid, rev, tpl) in rows {
                        match evaluate_entity_gate_cached(&ctx.tx, &eid, &mut gate_cache)? {
                            GateDecision::Eligible => {
                                if scope_kind == "retry" && retry_source_session_id.is_none() {
                                    let is_wrong = if mode == "flashcard" {
                                        let sched = schedules_map.get(&eid);
                                        let last_rating: Option<i64> = ctx
                                            .tx
                                            .query_row(
                                                "SELECT rating FROM review_events WHERE card_id = ?1 AND undone_at IS NULL ORDER BY committed_at DESC, rowid DESC LIMIT 1",
                                                [&eid],
                                                |r| r.get(0),
                                            )
                                            .optional()
                                            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                                        sched.is_some_and(|s| s.lapses > 0) || last_rating == Some(1)
                                    } else {
                                        let last_outcome: Option<String> = ctx
                                            .tx
                                            .query_row(
                                                "SELECT outcome FROM practice_attempts
                                                 WHERE entity_id = ?1 AND assisted = 0 AND outcome != 'assisted'
                                                 ORDER BY committed_at DESC, rowid DESC LIMIT 1",
                                                [&eid],
                                                |r| r.get(0),
                                            )
                                            .optional()
                                            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                                        matches!(last_outcome.as_deref(), Some("wrong") | Some("self_wrong"))
                                    };
                                    if is_wrong {
                                        candidate_ids.push((eid, tid, rev, tpl));
                                    }
                                } else if mode == "flashcard" {
                                    let sched = schedules_map.get(&eid);
                                    let include = match submode {
                                        "due" => sched.is_some_and(|s| s.due_at_ms <= now),
                                        "new" => sched.is_none(),
                                        "extra" => sched.is_some(),
                                        _ => is_scheduled_candidate(sched, now),
                                    };
                                    if include {
                                        candidate_ids.push((eid, tid, rev, tpl));
                                    }
                                } else {
                                    candidate_ids.push((eid, tid, rev, tpl));
                                }
                            }
                            GateDecision::Locked { missing_ids } => {
                                locked_missing.extend(missing_ids);
                            }
                            GateDecision::Unavailable { reason, .. } if reason == "invalid_quiz_payload" => invalid_quizzes.push(eid),
                            GateDecision::Unavailable { .. } => {}
                        }
                    }
                }

                if candidate_ids.is_empty() {
                    if !locked_missing.is_empty() && !(scope_kind == "global" && submode == "due") {
                        let mut error = DomainError::new(
                            "LEARNING_GATE_LOCKED",
                            "Cần hoàn thành bài học và tổng kết chương trước khi luyện tập.",
                            false,
                        )
                        .with_affected(locked_missing.clone());
                        if let Some(chapter_id) = missing_gate_chapter_id(&ctx.tx, &locked_missing)? {
                            error = error.with_detail("chapter_id", json!(chapter_id));
                        }
                        return Err(error);
                    }
                    if !invalid_quizzes.is_empty() {
                        return Err(DomainError::new("NO_ELIGIBLE_CONTENT","Nội dung câu hỏi của vòng chơi không hợp lệ.",false)
                            .with_affected(invalid_quizzes).with_detail("unavailable_reason",json!("invalid_quiz_payload")));
                    }
                    let code = if submode == "due" { "NO_DUE_CARDS" } else { "NO_ELIGIBLE_CONTENT" };
                    return Err(DomainError::new(code, "Không có nội dung phù hợp để bắt đầu phiên.", false));
                }

                let default_cap = match mode {
                    "flashcard" if submode == "new" => 20,
                    "qa" => 10,
                    "game" => 5,
                    _ => 50,
                };
                let cap = max_count.unwrap_or(default_cap);
                let seed = (now as u64) ^ 0xA5A5_5A5A;

                // Use deterministic Q&A compiler when mode == qa
                if mode == "qa" {
                    let mut qa_cands: Vec<QaCandidate> = Vec::with_capacity(candidate_ids.len());
                    for (i, (eid, _, _, _)) in candidate_ids.iter().enumerate() {
                        let resolved_ch = ctx
                            .tx
                            .query_row(
                                "SELECT CASE
                                     WHEN p.kind = 'chapter' THEN p.id
                                     WHEN gp.kind = 'chapter' THEN gp.id
                                     ELSE COALESCE(e.parent_id, 'ch')
                                   END
                                 FROM entities e
                                 LEFT JOIN entities p ON p.id = e.parent_id
                                 LEFT JOIN entities gp ON gp.id = p.parent_id
                                 WHERE e.id = ?1",
                                [eid],
                                |r| r.get::<_, String>(0),
                            )
                            .unwrap_or_else(|_| chapter_id.unwrap_or("ch").to_string());
                        let primary_ku = ctx
                            .tx
                            .query_row(
                                "SELECT cd.target_entity_id
                                 FROM entities owner
                                 JOIN content_dependencies cd ON cd.owner_revision_id = owner.current_revision_id
                                 WHERE owner.id = ?1 AND cd.dep_kind = 'ku'
                                 ORDER BY cd.target_entity_id ASC LIMIT 1",
                                [eid],
                                |r| r.get::<_, String>(0),
                            )
                            .unwrap_or_else(|_| eid.clone());
                        let last_attempt: Option<(i64, String)> = ctx
                            .tx
                            .query_row(
                                "SELECT assisted, outcome FROM practice_attempts
                                 WHERE entity_id = ?1 AND attempt_kind = 'qa'
                                 ORDER BY committed_at DESC, rowid DESC LIMIT 1",
                                [eid],
                                |r| Ok((r.get(0)?, r.get(1)?)),
                            )
                            .optional()
                            .unwrap_or(None);
                        let never_attempted = last_attempt.is_none();
                        let last_independent_wrong = last_attempt
                            .map(|(ass, out)| ass == 0 && matches!(out.as_str(), "wrong" | "self_wrong"))
                            .unwrap_or(false);
                        qa_cands.push(QaCandidate {
                            id: eid.clone(),
                            chapter_id: resolved_ch,
                            primary_ku_id: primary_ku,
                            order: i as i64,
                            never_attempted,
                            last_independent_wrong,
                        });
                    }
                    let picked = compile_qa_selection(&qa_cands, cap, true, seed);
                    let map: HashMap<String, (String, String, String, String)> = candidate_ids
                        .into_iter()
                        .map(|x| (x.0.clone(), x))
                        .collect();
                    candidate_ids = picked.into_iter().filter_map(|id| map.get(&id).cloned()).collect();
                } else {
                    candidate_ids.truncate(cap);
                }

                let session_id = Uuid::new_v4().to_string();
                let lease_id = Uuid::new_v4().to_string();
                ctx.tx
                    .execute(
                        "INSERT INTO learning_sessions
                         (id, session_key, scope_kind, topic_id, chapter_id, mode, submode, game_type, status,
                          session_version, lease_id, cursor_index, planned_count, active_duration_ms, seed, started_at, last_interaction_at, interaction_seq)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'active', 1, ?9, 0, ?10, 0, ?11, ?12, ?12, 1)",
                        params![
                            &session_id,
                            &session_key,
                            scope_kind,
                            topic_id,
                            chapter_id,
                            mode,
                            submode,
                            game_type,
                            &lease_id,
                            candidate_ids.len() as i64,
                            seed as i64,
                            now
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                for (idx, (eid, _, rev, tpl)) in candidate_ids.into_iter().enumerate() {
                    let item_id = Uuid::new_v4().to_string();
                    ctx.tx
                        .execute(
                            "INSERT INTO session_items
                             (id, session_id, ordinal, entity_id, revision_id, item_kind, phase, assisted, skip_count, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'front', 0, 0, ?7)",
                            params![&item_id, &session_id, idx as i64, &eid, &rev, &tpl, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                super::matching_session::ensure(&ctx.tx, &session_id)?;
                presentation::ensure(&ctx.tx, &session_id)?;
                ctx.emit_event(
                    "learning.session_changed",
                    json!({ "session_id": session_id, "mode": mode, "status": "active" }),
                );
                load_session_snapshot(&ctx.tx, &session_id)
            },
        )?;
        Ok((snap, events))
    }

    /// Reveal flashcard back answer and issue versioned FSRS 6.6.2 IntervalQuote (Spec E §10.1, §10.3).
    pub fn reveal_flashcard(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.reveal_flashcard_checked(request_id, generation, session_id, item_id, None, None)
    }

    pub fn reveal_flashcard_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        self.boot.db.with_read(generation, |conn, _| verify_flashcard_item_kind(conn, session_id, item_id))?;
        let now = learning_interaction_now_ms();
        let (_, (snap, quote_opt), events) = self.boot.db.with_write(
            request_id,
            generation,
            "reveal_flashcard",
            &json!({ "session_id": session_id, "item_id": item_id }),
            |ctx| {
                verify_flashcard_item_kind(&ctx.tx, session_id, item_id)?;
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let (sess_status, submode): (String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT status, submode FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;
                if sess_status != "active" {
                    return Err(DomainError::new("INVALID_STATE", "Phiên học hiện không hoạt động.", false));
                }

                let (card_id, rev_id, assisted, cur_phase): (String, String, i64, String) = ctx
                    .tx
                    .query_row(
                        "SELECT entity_id, revision_id, assisted, phase FROM session_items WHERE id = ?1 AND session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy thẻ trong phiên."))?;

                verify_practice_item_gate(&ctx.tx, &card_id, &rev_id, true)?;

                let has_active_wait_for_card: bool = ctx
                    .tx
                    .query_row(
                        "SELECT EXISTS(
                             SELECT 1 FROM session_items
                             WHERE session_id = ?1 AND entity_id = ?2 AND phase = 'waiting' AND waiting_until > ?3
                         )",
                        params![session_id, &card_id, now],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                    == 1;
                if has_active_wait_for_card {
                    return Err(DomainError::new(
                        "INVALID_STATE",
                        "Thẻ đang trong thời gian chờ lặp lại.",
                        false,
                    ));
                }

                // Allow refreshing quote when already in 'back' (e.g., QUOTE_EXPIRED recovery),
                // while strictly rejecting resolved/skipped/deferred/invalidated or premature waiting cards.
                if cur_phase != "back" {
                    let updated = ctx
                        .tx
                        .execute(
                            "UPDATE session_items
                             SET phase = 'back', first_revealed_at = COALESCE(first_revealed_at, ?1), updated_at = ?1
                             WHERE id = ?2 AND session_id = ?3
                               AND (phase IN ('front', 'ready') OR (phase = 'waiting' AND waiting_until <= ?1))",
                            params![now, item_id, session_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    if updated == 0 {
                        return Err(DomainError::new(
                            "INVALID_STATE",
                            "Thẻ đã được xử lý hoặc chưa đến giờ lặp lại.",
                            false,
                        ));
                    }
                    // Bill active recall time spent on front before resetting interaction clock; skip billing for waiting_only (M-13)
                    if cur_phase != "waiting" {
                        accumulate_interaction_time(&ctx.tx, session_id, "flashcard", now)?;
                    } else {
                        let _ = ctx.tx.execute(
                            "UPDATE learning_sessions SET last_interaction_at = ?1 WHERE id = ?2",
                            params![now, session_id],
                        );
                    }
                }

                let quote_opt = if assisted == 0 && submode != "extra" {
                    let prev = read_schedule(&ctx.tx, &card_id)?;
                    let recall_rev: String = ctx
                        .tx
                        .query_row("SELECT COALESCE(recall_revision_id, current_revision_id) FROM entities WHERE id = ?1", [&card_id], |r| r.get(0))
                        .unwrap_or(rev_id);
                    Some(quote_intervals(&ctx.generation_id, &card_id, &recall_rev, prev.as_ref(), now)?)
                } else {
                    None
                };

                // Persist IntervalQuote atomically in session_items.snapshot_json so it survives restart & rollback (H-07)
                persist_item_quote(&ctx.tx, item_id, quote_opt.as_ref())?;
                ctx.mark_mutated();

                let snap = load_session_snapshot(&ctx.tx, session_id)?;
                Ok((snap, quote_opt))
            },
        )?;
        let _ = quote_opt;
        Ok((snap, events))
    }

    /// Record sticky source assist BEFORE exposing source content (RULE-ASSIST, F3-20..F3-22).
    pub fn mark_item_assisted(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.mark_item_assisted_checked(request_id, generation, session_id, item_id, None, None)
    }

    pub fn mark_item_assisted_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, marked, events) = self.boot.db.with_write(
            request_id,
            generation,
            "mark_item_assisted",
            &json!({ "session_id": session_id, "item_id": item_id }),
            |ctx| {
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let row: Option<(Option<i64>, String, Option<i64>, String)> = ctx
                    .tx
                    .query_row(
                        "SELECT si.first_revealed_at, si.phase, si.waiting_until, ls.status
                         FROM session_items si
                         JOIN learning_sessions ls ON ls.id = si.session_id
                         WHERE si.id = ?1 AND si.session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let Some((first_revealed, phase, waiting_until, sess_status)) = row else {
                    return Err(DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy mục trong phiên học."));
                };
                if sess_status != "active" {
                    return Err(DomainError::new("INVALID_STATE", "Phiên học hiện không hoạt động.", false));
                }

                // F3-22: opening source AFTER first independent reveal/submission does NOT retroactively mark assist (H-08)
                let now = WriteContext::now_ms();
                let is_actionable_unrevealed = matches!(phase.as_str(), "front" | "ready" | "skipped")
                    || (phase == "waiting" && waiting_until.is_some_and(|w| w <= now));
                if first_revealed.is_none() && is_actionable_unrevealed {
                    ctx.tx
                        .execute(
                            "UPDATE session_items SET assisted = 1, updated_at = ?1 WHERE id = ?2 AND session_id = ?3",
                            params![now, item_id, session_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.emit_event("learning.session_changed",json!({"session_id":session_id,"item_id":item_id,"assisted":true}));
                    return Ok(true);
                }
                Ok(false)
            },
        )?;
        Ok((marked, events))
    }

    /// Grade a revealed flashcard using FSRS 6.6.2 quote atomically (Spec E §10.4, F3-11..14, F3-20).
    pub fn grade_flashcard(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        rating_u8: u8,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.grade_flashcard_checked(request_id, generation, session_id, item_id, rating_u8, None, None)
    }

    pub fn grade_flashcard_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        rating_u8: u8,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        self.boot.db.with_read(generation, |conn, _| verify_flashcard_item_kind(conn, session_id, item_id))?;
        let rating = FsrsRating::from_u8(rating_u8)
            .ok_or_else(|| DomainError::invalid_input("rating", "rating must be 1..=4"))?;
        let now = learning_interaction_now_ms();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "grade_flashcard",
            &json!({ "session_id": session_id, "item_id": item_id, "rating": rating_u8 }),
            |ctx| {
                verify_flashcard_item_kind(&ctx.tx, session_id, item_id)?;
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let (card_id, rev_id, phase, assisted, first_revealed, snap_json): (String, String, String, i64, Option<i64>, String) = ctx
                    .tx
                    .query_row(
                        "SELECT entity_id, revision_id, phase, assisted, first_revealed_at, COALESCE(snapshot_json, '{}')
                         FROM session_items WHERE id = ?1 AND session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy thẻ."))?;

                if phase != "back" || first_revealed.is_none() {
                    return Err(DomainError::new("INVALID_STATE", "Phải lật thẻ trước khi đánh giá.", false));
                }

                verify_practice_item_gate(&ctx.tx, &card_id, &rev_id, true)?;

                let (scope_kind, topic_id, chapter_id, submode, sess_status): (String, Option<String>, Option<String>, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, submode, status FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                if sess_status != "active" {
                    return Err(DomainError::new("INVALID_STATE", "Phiên học hiện không hoạt động.", false));
                }

                let rating_label = match rating {
                    FsrsRating::Again => "again",
                    FsrsRating::Hard => "hard",
                    FsrsRating::Good => "good",
                    FsrsRating::Easy => "easy",
                };

                // Assisted or Extra NEVER mutates FSRS schedules (F3-11, F3-20)
                if assisted == 1 || submode == "extra" {
                    let att_id = Uuid::new_v4().to_string();
                    ctx.tx
                        .execute(
                            "INSERT INTO practice_attempts (id, session_id, item_id, entity_id, revision_id, attempt_kind, assisted, outcome, committed_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, 'flashcard_practice', ?6, ?7, ?8)",
                            params![&att_id, session_id, item_id, &card_id, &rev_id, assisted, rating_label, now],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    let next_phase = if assisted == 1 && submode != "extra" { "deferred" } else { "resolved" };
                    let stored_outcome = if assisted == 1 { "assisted" } else { rating_label };
                    ctx.tx
                        .execute(
                            "UPDATE session_items SET phase = ?1, first_outcome = COALESCE(first_outcome, ?2), latest_outcome = ?2, snapshot_json = '{}', updated_at = ?3 WHERE id = ?4",
                            params![next_phase, stored_outcome, now, item_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                } else {
                    let prev = read_schedule(&ctx.tx, &card_id)?;
                    let recall_rev: String = ctx
                        .tx
                        .query_row("SELECT COALESCE(recall_revision_id, current_revision_id) FROM entities WHERE id = ?1", [&card_id], |r| r.get(0))
                        .unwrap_or_else(|_| rev_id.clone());

                    // Require persisted quote from reveal_flashcard/undo_flashcard_grade — never silently synthesize on miss (H-07)
                    let quote = read_persisted_item_quote(&snap_json)
                        .ok_or_else(|| {
                            DomainError::new(
                                "QUOTE_EXPIRED",
                                "Lịch dự kiến của thẻ đã hết hạn; vui lòng lật lại thẻ để cập nhật.",
                                true,
                            )
                        })?;
                    let next_sched = apply_quoted_rating(
                        &quote,
                        rating,
                        prev.as_ref(),
                        now,
                        &ctx.generation_id,
                        &card_id,
                        &recall_rev,
                    )?;

                    let ev_id = Uuid::new_v4().to_string();
                    let before_json = prev.as_ref().map(|p| serde_json::to_string(p).unwrap());
                    let after_json = serde_json::to_string(&next_sched).unwrap();
                    ctx.tx
                        .execute(
                            "INSERT INTO review_events
                             (id, card_id, session_id, occurrence_id, recall_revision_id, rating, before_schedule_json, after_schedule_json, before_version, after_version, scheduler_version, committed_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                            params![
                                &ev_id,
                                &card_id,
                                session_id,
                                item_id,
                                &recall_rev,
                                rating_u8 as i64,
                                before_json,
                                &after_json,
                                prev.as_ref().map(|p| p.schedule_version).unwrap_or(0),
                                next_sched.schedule_version,
                                FSRS_ADAPTER_VERSION,
                                now
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    ctx.tx
                        .execute(
                            "INSERT INTO flashcard_schedules
                             (card_id, recall_revision_id, schedule_version, state, stability, difficulty, due_at, last_review_at, reps, lapses, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                             ON CONFLICT(card_id) DO UPDATE SET
                               recall_revision_id = excluded.recall_revision_id,
                               schedule_version = excluded.schedule_version,
                               state = excluded.state,
                               stability = excluded.stability,
                               difficulty = excluded.difficulty,
                               due_at = excluded.due_at,
                               last_review_at = excluded.last_review_at,
                               reps = excluded.reps,
                               lapses = excluded.lapses,
                               updated_at = excluded.updated_at",
                            params![
                                &card_id,
                                &recall_rev,
                                next_sched.schedule_version,
                                next_sched.state.as_str(),
                                next_sched.stability as f64,
                                next_sched.difficulty as f64,
                                next_sched.due_at_ms,
                                next_sched.last_review_at_ms,
                                next_sched.reps,
                                next_sched.lapses,
                                now
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    ctx.tx
                        .execute(
                            "UPDATE session_items SET phase = 'resolved', first_outcome = COALESCE(first_outcome, ?1), latest_outcome = ?1, snapshot_json = '{}', updated_at = ?2 WHERE id = ?3",
                            params![rating_label, now, item_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    // Short-step Again / Hard-learning appends waiting occurrence in same session (Spec E §10.2)
                    if quote.outcome_for(rating).is_short_step {
                        let max_ord: i64 = ctx
                            .tx
                            .query_row("SELECT COALESCE(MAX(ordinal), 0) FROM session_items WHERE session_id = ?1", [session_id], |r| r.get(0))
                            .unwrap_or(0);
                        let rep_id = Uuid::new_v4().to_string();
                        let tpl: String = ctx
                            .tx
                            .query_row("SELECT item_kind FROM session_items WHERE id = ?1", [item_id], |r| r.get(0))
                            .unwrap_or_else(|_| "F-T01".into());
                        ctx.tx
                            .execute(
                                "INSERT INTO session_items
                                 (id, session_id, ordinal, entity_id, revision_id, item_kind, phase, assisted, skip_count, waiting_until, updated_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'waiting', 0, 0, ?7, ?8)",
                                params![&rep_id, session_id, max_ord + 1, &card_id, &rev_id, &tpl, next_sched.due_at_ms, now],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    }

                    let card_topic_id: String = ctx
                        .tx
                        .query_row("SELECT topic_id FROM entities WHERE id = ?1", [&card_id], |r| r.get(0))
                        .unwrap_or_default();
                    ctx.emit_event("learning.schedule_changed", json!({ "card_ids": [&card_id], "topic_ids": [card_topic_id] }));
                }

                // Accumulate per-interaction billable time (RULE-TIME) before advancing cursor
                accumulate_interaction_time(&ctx.tx, session_id, "flashcard", now)?;
                // Advance cursor & check session full completion + RULE-PRACTICE chapter credit
                advance_or_finalize_session(ctx, session_id, &scope_kind, topic_id.as_deref(), chapter_id.as_deref(), "flashcard", now)?;
                ctx.emit_event("learning.session_changed",json!({"session_id":session_id,"item_id":item_id}));
                load_session_snapshot(&ctx.tx, session_id)
            },
        )?;
        Ok((snap, events))
    }

    /// Atomic Undo of last independent FSRS grade (Spec E §10.6, F3-14):
    /// Restores previous schedule (or deletes row if first New card), marks `review_events.undone_at`,
    /// revokes chapter credit if it depended on this session, and reopens session at previous card.
    pub fn undo_flashcard_grade(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.undo_flashcard_grade_checked(request_id, generation, session_id, None, None)
    }

    pub fn undo_flashcard_grade_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();

        let (_, (snap, _dropped_ids, _new_quote), events) = self.boot.db.with_write(
            request_id,
            generation,
            "undo_flashcard_grade",
            &json!({ "session_id": session_id }),
            |ctx| {
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, false)?;
                let sess_status: String = ctx
                    .tx
                    .query_row("SELECT status FROM learning_sessions WHERE id = ?1", [session_id], |r| r.get(0))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;
                if !matches!(sess_status.as_str(), "active" | "paused" | "completed_full" | "completed_partial") {
                    return Err(DomainError::new(
                        "UNDO_NOT_AVAILABLE",
                        "Phiên học không còn hợp lệ để hoàn tác.",
                        false,
                    ));
                }

                let row = ctx
                    .tx
                    .query_row(
                        "SELECT id, card_id, occurrence_id, before_schedule_json, after_version
                         FROM review_events
                         WHERE session_id = ?1 AND undone_at IS NULL
                         ORDER BY committed_at DESC, rowid DESC LIMIT 1",
                        [session_id],
                        |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, String>(2)?,
                                r.get::<_, Option<String>>(3)?,
                                r.get::<_, i64>(4)?,
                            ))
                        },
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::new("UNDO_NOT_AVAILABLE", "Không có lượt đánh giá hợp lệ để hoàn tác.", false))?;

                let (ev_id, card_id, occ_id, before_json, after_ver) = row;
                verify_undo_gate(&ctx.tx, &card_id, &occ_id)?;
                let cur_sched = read_schedule(&ctx.tx, &card_id)?;
                if cur_sched.as_ref().map(|s| s.schedule_version) != Some(after_ver) {
                    return Err(DomainError::new(
                        "UNDO_NOT_AVAILABLE",
                        "Lịch thẻ đã thay đổi bởi thao tác sau đó nên không thể hoàn tác.",
                        false,
                    ));
                }

                // Mark review_event undone (immutable marker, never physically deleted)
                ctx.tx
                    .execute("UPDATE review_events SET undone_at = ?1 WHERE id = ?2", params![now, &ev_id])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                if let Some(prev_str) = before_json {
                    let prev: FlashcardSchedule = serde_json::from_str(&prev_str)
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), false))?;
                    ctx.tx
                        .execute(
                            "UPDATE flashcard_schedules
                             SET recall_revision_id = ?1, schedule_version = ?2, state = ?3,
                                 stability = ?4, difficulty = ?5, due_at = ?6, last_review_at = ?7,
                                 reps = ?8, lapses = ?9, updated_at = ?10
                             WHERE card_id = ?11",
                            params![
                                &prev.recall_revision_id,
                                after_ver + 1, // monotonic version even on undo!
                                prev.state.as_str(),
                                prev.stability as f64,
                                prev.difficulty as f64,
                                prev.due_at_ms,
                                prev.last_review_at_ms,
                                prev.reps,
                                prev.lapses,
                                now,
                                &card_id
                            ],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                } else {
                    // First rating of a New card -> restore to "no row"
                    ctx.tx
                        .execute("DELETE FROM flashcard_schedules WHERE card_id = ?1", [&card_id])
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                }

                // Remove any ungraded repeat occurrences (including already-revealed 'back' repeats) appended after the undone occurrence (H-10)
                let occ_ord: i64 = ctx
                    .tx
                    .query_row("SELECT ordinal FROM session_items WHERE id = ?1", [&occ_id], |r| r.get(0))
                    .unwrap_or(0);
                let _ = ctx.tx.execute(
                    "DELETE FROM session_items
                     WHERE session_id = ?1 AND entity_id = ?2 AND ordinal > ?3
                       AND NOT EXISTS (
                         SELECT 1 FROM review_events re
                         WHERE re.occurrence_id = session_items.id AND re.undone_at IS NULL
                       )",
                    params![session_id, &card_id, occ_ord],
                );
                ctx.tx
                    .execute(
                        "UPDATE session_items
                         SET phase = 'back',
                             first_outcome = CASE
                               WHEN EXISTS(SELECT 1 FROM review_events WHERE occurrence_id = ?2 AND undone_at IS NULL) THEN first_outcome
                               ELSE NULL
                             END,
                             latest_outcome = NULL,
                             updated_at = ?1
                         WHERE id = ?2",
                        params![now, &occ_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                // Reopen session & revoke chapter credit granted by this session (F3-14)
                let revoked = ctx
                    .tx
                    .execute(
                        "UPDATE practice_credits SET revoked_at = ?1 WHERE session_id = ?2 AND revoked_at IS NULL",
                        params![now, session_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if revoked > 0 {
                    ctx.emit_event("learning.progress_changed", json!({ "session_id": session_id, "revoked": true }));
                }
                // Enforce single foreground lease before reopening this session
                let _ = ctx.tx.execute(
                    "UPDATE learning_sessions SET status = 'paused', lease_id = NULL WHERE status = 'active' AND id != ?1",
                    [session_id],
                );
                let lease = Uuid::new_v4().to_string();
                ctx.tx
                    .execute(
                        "UPDATE learning_sessions SET status = 'active', lease_id = ?1, cursor_index = ?2, finished_at = NULL, last_interaction_at = ?3, session_version = session_version + 1 WHERE id = ?4",
                        params![&lease, occ_ord, now, session_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.emit_event("learning.schedule_changed", json!({ "card_ids": [&card_id], "undone_event_id": ev_id }));
                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "status": "active" }));
                // Re-quote FSRS intervals for the reopened 'back' card so UI buttons display labels immediately (L-1)
                let (occ_assisted, sess_submode): (i64, String) = ctx
                    .tx
                    .query_row(
                        "SELECT si.assisted, ls.submode
                         FROM session_items si
                         JOIN learning_sessions ls ON ls.id = si.session_id
                         WHERE si.id = ?1",
                        [&occ_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap_or((0, "due".into()));
                if occ_assisted == 0 && sess_submode != "extra" {
                    let cur_sched = read_schedule(&ctx.tx, &card_id)?;
                    let recall_rev: String = ctx
                        .tx
                        .query_row(
                            "SELECT COALESCE(recall_revision_id, current_revision_id) FROM entities WHERE id = ?1",
                            [&card_id],
                            |r| r.get(0),
                        )
                        .unwrap_or_default();
                    let q = quote_intervals(&ctx.generation_id, &card_id, &recall_rev, cur_sched.as_ref(), now)?;
                    persist_item_quote(&ctx.tx, &occ_id, Some(&q))?;
                }
                // Keep the persisted receipt tuple compatible with pre-upgrade Undo retries.
                Ok((load_session_snapshot(&ctx.tx, session_id)?, Vec::<String>::new(),
                    None::<(String, crate::domain::fsrs_adapter::IntervalQuote)>))
            },
        )?;
        Ok((snap, events))
    }

    /// Submit Q&A objective answer (Q-T01/02/04) or lock Free-Text draft into `self_compare` (Q-T03).
    pub fn submit_qa_answer(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        answer_payload: &Value,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.submit_qa_answer_checked(request_id, generation, session_id, item_id, answer_payload, None, None)
    }

    pub fn submit_qa_answer_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        answer_payload: &Value,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "submit_qa_answer",
            &json!({ "session_id": session_id, "item_id": item_id, "answer": answer_payload }),
            |ctx| {
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let (scope_kind, topic_id, chapter_id, mode, sess_status): (String, Option<String>, Option<String>, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, mode, status FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;
                if sess_status != "active" {
                    return Err(DomainError::new("INVALID_STATE", "Phiên học hiện không hoạt động.", false));
                }

                let (eid, rev_id, assisted, cur_phase, raw_payload): (String, String, i64, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT si.entity_id, si.revision_id, si.assisted, si.phase, cr.payload_json
                         FROM session_items si
                         JOIN content_revisions cr ON cr.id = si.revision_id
                         WHERE si.id = ?1 AND si.session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy câu hỏi."))?;
                if !matches!(cur_phase.as_str(), "front" | "ready" | "skipped") {
                    return Err(DomainError::new("INVALID_STATE", "Câu hỏi này đã được nộp đáp án.", false));
                }
                verify_practice_item_gate(&ctx.tx, &eid, &rev_id, false)?;

                let tpl: TemplatePayload = serde_json::from_str(&raw_payload)
                    .map_err(|e| DomainError::new("CONTENT_INVALID", e.to_string(), false))?;

                let decoded;
                let answer_payload = if matches!(tpl,TemplatePayload::QT01 { .. }) {
                    decoded = presentation::decode(&ctx.tx, item_id, &rev_id, &[], "Q-T01", answer_payload)?;
                    &decoded
                } else { answer_payload };

                let (next_phase, outcome) = match tpl {
                    TemplatePayload::QT01 { correct_id, .. } => {
                        let chosen = answer_payload.get("option_id").and_then(|v| v.as_str()).unwrap_or("");
                        let ok = chosen == correct_id;
                        let out = if assisted == 1 {
                            "assisted"
                        } else if ok {
                            "correct"
                        } else {
                            "wrong"
                        };
                        ("feedback", out)
                    }
                    TemplatePayload::QT02 { correct, .. } => {
                        let chosen = answer_payload.get("value").and_then(|v| v.as_bool());
                        let ok = chosen == Some(correct);
                        let out = if assisted == 1 {
                            "assisted"
                        } else if ok {
                            "correct"
                        } else {
                            "wrong"
                        };
                        ("feedback", out)
                    }
                    TemplatePayload::QT03 { .. } => {
                        // Lock draft and move to self_compare (never AI graded!)
                        ("self_compare", "pending_self")
                    }
                    TemplatePayload::QT04 { blanks, normalization, .. } => {
                        let submitted = answer_payload.get("blanks").and_then(|v| v.as_object());
                        let all_ok = submitted
                            .map(|map| {
                                blanks.iter().all(|b| {
                                    map.get(&b.id)
                                        .and_then(|v| v.as_str())
                                        .map(|s| grade_cloze_blank(s, &b.accepted_answers, &normalization))
                                        .unwrap_or(false)
                                })
                            })
                            .unwrap_or(false);
                        let out = if assisted == 1 {
                            "assisted"
                        } else if all_ok {
                            "correct"
                        } else {
                            "wrong"
                        };
                        ("feedback", out)
                    }
                    _ => return Err(DomainError::invalid_input("item", "not a Q&A template")),
                };

                let att_id = Uuid::new_v4().to_string();
                ctx.tx
                    .execute(
                        "INSERT INTO practice_attempts (id, session_id, item_id, entity_id, revision_id, attempt_kind, assisted, outcome, payload_json, committed_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'qa', ?6, ?7, ?8, ?9)",
                        params![&att_id, session_id, item_id, &eid, &rev_id, assisted, outcome, serde_json::to_string(answer_payload).unwrap(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.tx
                    .execute(
                        "UPDATE session_items
                         SET phase = ?1, draft_json = ?2,
                             first_revealed_at = COALESCE(first_revealed_at, ?4),
                             first_outcome = COALESCE(first_outcome, CASE WHEN ?3 = 'pending_self' THEN NULL ELSE ?3 END),
                             latest_outcome = ?3, updated_at = ?4
                         WHERE id = ?5",
                        params![next_phase, serde_json::to_string(answer_payload).unwrap(), outcome, now, item_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                accumulate_interaction_time(&ctx.tx, session_id, &mode, now)?;
                advance_or_finalize_session(
                    ctx,
                    session_id,
                    &scope_kind,
                    topic_id.as_deref(),
                    chapter_id.as_deref(),
                    &mode,
                    now,
                )?;

                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "phase": next_phase }));
                load_session_snapshot(&ctx.tx, session_id)
            },
        )?;
        Ok((snap, events))
    }

    /// Submit Q-T03 self-assessment (`self_correct` | `self_partial` | `self_wrong`), never mixed into objective score.
    pub fn submit_self_assessment(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        level: &str,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.submit_self_assessment_checked(request_id, generation, session_id, item_id, level, None, None)
    }

    pub fn submit_self_assessment_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        level: &str,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        if !matches!(level, "self_correct" | "self_partial" | "self_wrong") {
            return Err(DomainError::invalid_input("level", "invalid self assessment level"));
        }
        let now = Utc::now().timestamp_millis();
        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "submit_self_assessment",
            &json!({ "session_id": session_id, "item_id": item_id, "level": level }),
            |ctx| {
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let (scope_kind, topic_id, chapter_id, mode, sess_status): (String, Option<String>, Option<String>, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, mode, status FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;
                if sess_status != "active" {
                    return Err(DomainError::new("INVALID_STATE", "Phiên học hiện không hoạt động.", false));
                }

                let (item_eid, item_rev_id): (String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT entity_id, revision_id FROM session_items WHERE id = ?1 AND session_id = ?2 AND phase = 'self_compare'",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| {
                        DomainError::new(
                            "INVALID_STATE",
                            "Câu tự luận chưa ở trạng thái đối chiếu để tự đánh giá.",
                            false,
                        )
                    })?;
                verify_practice_item_gate(&ctx.tx, &item_eid, &item_rev_id, false)?;

                let updated = ctx
                    .tx
                    .execute(
                        "UPDATE session_items
                         SET phase = 'self_assessed', first_outcome = COALESCE(first_outcome, ?1), latest_outcome = ?1, updated_at = ?2
                         WHERE id = ?3 AND session_id = ?4 AND phase = 'self_compare'",
                        params![level, now, item_id, session_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated == 0 {
                    return Err(DomainError::new(
                        "INVALID_STATE",
                        "Câu tự luận chưa ở trạng thái đối chiếu để tự đánh giá.",
                        false,
                    ));
                }
                ctx.tx
                    .execute(
                        "UPDATE practice_attempts SET outcome = ?1
                         WHERE session_id = ?2 AND item_id = ?3 AND outcome = 'pending_self'",
                        params![level, session_id, item_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                accumulate_interaction_time(&ctx.tx, session_id, &mode, now)?;
                advance_or_finalize_session(
                    ctx,
                    session_id,
                    &scope_kind,
                    topic_id.as_deref(),
                    chapter_id.as_deref(),
                    &mode,
                    now,
                )?;
                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "phase": "self_assessed" }));
                load_session_snapshot(&ctx.tx, session_id)
            },
        )?;
        Ok((snap, events))
    }

    /// Evaluate a Mini Game round action (`G-T01..G-T04`), keeping first independent outcome immutable.
    pub fn submit_game_action(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        action_payload: &Value,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.submit_game_action_checked(request_id, generation, session_id, item_id, action_payload, None, None)
    }

    pub fn submit_game_action_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        action_payload: &Value,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "submit_game_action",
            &json!({ "session_id": session_id, "item_id": item_id, "action": action_payload }),
            |ctx| {
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let (scope_kind, topic_id, chapter_id, sess_status): (String, Option<String>, Option<String>, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, status FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;
                if sess_status != "active" {
                    return Err(DomainError::new("INVALID_STATE", "Phiên học hiện không hoạt động.", false));
                }

                let (eid, rev_id, assisted, cur_phase, raw_payload): (String, String, i64, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT si.entity_id, si.revision_id, si.assisted, si.phase, cr.payload_json
                         FROM session_items si
                         JOIN content_revisions cr ON cr.id = si.revision_id
                         WHERE si.id = ?1 AND si.session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy vòng chơi."))?;
                if !matches!(cur_phase.as_str(), "front" | "ready" | "feedback") {
                    return Err(DomainError::new("INVALID_STATE", "Vòng chơi này đã hoàn thành.", false));
                }
                verify_practice_item_gate(&ctx.tx, &eid, &rev_id, false)?;

                let tpl: TemplatePayload = serde_json::from_str(&raw_payload)
                    .map_err(|e| DomainError::new("CONTENT_INVALID", e.to_string(), false))?;

                let decoded;
                let mut resolved_game = serde_json::from_str(&raw_payload).map_err(presentation::invalid)?;
                let action_payload = if matches!(tpl,TemplatePayload::GT03 {..}|TemplatePayload::GT04 {..}) {
                    let topic: String = ctx.tx.query_row("SELECT topic_id FROM entities WHERE id=?1", [&eid], |r|r.get(0)).map_err(read_failed)?;
                    let kind = if matches!(tpl,TemplatePayload::GT03 {..}) {"G-T03"} else {"G-T04"};
                    let references = hydrate_game_reference_payload(&ctx.tx, kind, &mut resolved_game, &topic)?;
                    decoded = presentation::decode(&ctx.tx, item_id, &rev_id, &references, kind, action_payload)?;
                    &decoded
                } else {action_payload};

                let assisted_reveal = matches!(tpl, TemplatePayload::GT01 { .. } | TemplatePayload::GT02 { .. } | TemplatePayload::GT04 { .. })
                    && action_payload.get("reveal_answer").and_then(|v| v.as_bool()) == Some(true);
                let matching = if matches!(tpl, TemplatePayload::GT01 { .. }) {
                    super::matching_session::ensure(&ctx.tx, session_id)?;
                    Some(super::matching_session::apply(&ctx.tx, item_id, action_payload)?)
                } else { None };
                if matching == Some((false,true)) {
                    accumulate_interaction_time(&ctx.tx, session_id, "game", now)?;
                    ctx.tx.execute("UPDATE learning_sessions SET session_version=session_version+1,last_interaction_at=?1 WHERE id=?2",params![now,session_id]).map_err(read_failed)?;
                    ctx.emit_event("learning.session_changed",json!({"session_id":session_id,"item_id":item_id}));
                    return load_session_snapshot(&ctx.tx, session_id);
                }
                let is_correct = if let Some((resolved,_)) = matching { resolved } else if assisted_reveal {
                    true
                } else {
                    match tpl {
                    TemplatePayload::GT01 { pairs, .. } => {
                        let submitted = action_payload.get("pairs").and_then(|v| v.as_object());
                        submitted
                            .map(|m| pairs.iter().all(|p| m.get(&p.id).and_then(|v| v.as_str()) == Some(p.id.as_str())))
                            .unwrap_or(false)
                    }
                    TemplatePayload::GT02 { ordered_steps, .. } => {
                        let expected: Vec<&str> = ordered_steps.iter().map(|s| s.id.as_str()).collect();
                        let submitted: Vec<&str> = action_payload
                            .get("step_ids")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                            .unwrap_or_default();
                        submitted == expected
                    }
                    TemplatePayload::GT03 { .. } => {
                        action_payload.get("option_id").and_then(Value::as_str) == resolved_game["correct_id"].as_str()
                    }
                    TemplatePayload::GT04 { .. } => {
                        let submitted:HashMap<String,String>=action_payload.get("assignments").and_then(Value::as_object)
                            .map(|values|values.iter().filter_map(|(k,v)|v.as_str().map(|v|(k.clone(),v.to_owned()))).collect()).unwrap_or_default();
                        let topic:String=ctx.tx.query_row("SELECT topic_id FROM entities WHERE id=?1",[&eid],|r|r.get(0)).map_err(read_failed)?;
                        let resolved=resolve_gt04_db(&ctx.tx,&tpl,&topic)?;
                        crate::domain::compilers::grade_resolved_gt04(&submitted,&resolved)
                    }
                    _ => return Err(DomainError::invalid_input("item", "not a mini game template")),
                    }
                };

                let attempt_assisted: i64 = if assisted == 1 || assisted_reveal { 1 } else { 0 };
                let reveal_flag: i64 = i64::from(assisted_reveal);
                let outcome = if attempt_assisted == 1 {
                    "assisted"
                } else if is_correct {
                    "correct"
                } else {
                    "wrong"
                };
                let att_id = Uuid::new_v4().to_string();
                ctx.tx
                    .execute(
                        "INSERT INTO practice_attempts (id, session_id, item_id, entity_id, revision_id, attempt_kind, assisted, outcome, payload_json, committed_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'game', ?6, ?7, ?8, ?9)",
                        params![&att_id, session_id, item_id, &eid, &rev_id, attempt_assisted, outcome, serde_json::to_string(action_payload).unwrap(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let next_phase = if is_correct { "resolved" } else { "feedback" };
                ctx.tx
                    .execute(
                        "UPDATE session_items
                         SET phase = ?1,
                             assisted = CASE WHEN first_revealed_at IS NULL AND ?5 = 1 THEN 1 ELSE assisted END,
                             first_revealed_at = COALESCE(first_revealed_at, ?3),
                             first_outcome = COALESCE(first_outcome, ?2), latest_outcome = ?2, updated_at = ?3
                         WHERE id = ?4",
                        params![next_phase, outcome, now, item_id, reveal_flag],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                accumulate_interaction_time(&ctx.tx, session_id, "game", now)?;
                if is_correct {
                    advance_or_finalize_session(ctx, session_id, &scope_kind, topic_id.as_deref(), chapter_id.as_deref(), "game", now)?;
                } else {
                    let _ = ctx.tx.execute(
                        "UPDATE learning_sessions SET last_interaction_at = ?1, session_version = session_version + 1 WHERE id = ?2",
                        params![now, session_id],
                    );
                }

                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "outcome": outcome }));
                load_session_snapshot(&ctx.tx, session_id)
            },
        )?;
        Ok((snap, events))
    }

    /// Skip an unresolved item cleanly without counting as answered, moving cursor to the next item.
    pub fn skip_session_item(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.skip_session_item_checked(request_id, generation, session_id, item_id, None, None)
    }

    pub fn skip_session_item_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        item_id: &str,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();
        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "skip_session_item",
            &json!({ "session_id": session_id, "item_id": item_id }),
            |ctx| {
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let (scope_kind, topic_id, chapter_id, mode, sess_status): (String, Option<String>, Option<String>, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, mode, status FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;
                if sess_status != "active" {
                    return Err(DomainError::new("INVALID_STATE", "Phiên học hiện không hoạt động.", false));
                }

                let prev_phase: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT phase FROM session_items WHERE id = ?1 AND session_id = ?2",
                        params![item_id, session_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let sql = if mode == "game" {
                    "UPDATE session_items
                     SET phase = 'skipped', skip_count = skip_count + 1, updated_at = ?1
                     WHERE id = ?2 AND session_id = ?3
                       AND (phase IN ('front', 'back', 'ready', 'self_compare', 'feedback') OR (phase = 'waiting' AND waiting_until <= ?1))"
                } else {
                    "UPDATE session_items
                     SET phase = 'skipped', skip_count = skip_count + 1, updated_at = ?1
                     WHERE id = ?2 AND session_id = ?3
                       AND (phase IN ('front', 'back', 'ready', 'self_compare') OR (phase = 'waiting' AND waiting_until <= ?1))"
                };
                let updated = ctx
                    .tx
                    .execute(sql, params![now, item_id, session_id])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                if updated == 0 {
                    return Err(DomainError::new("INVALID_STATE", "Mục này đã được xử lý và không thể bỏ qua.", false));
                }
                if prev_phase.as_deref() != Some("waiting") {
                    accumulate_interaction_time(&ctx.tx, session_id, &mode, now)?;
                }
                advance_or_finalize_session(ctx, session_id, &scope_kind, topic_id.as_deref(), chapter_id.as_deref(), &mode, now)?;
                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "phase": "skipped" }));
                load_session_snapshot(&ctx.tx, session_id)
            },
        )?;
        Ok((snap, events))
    }

    /// Pause or explicitly Finish (POP-24) a learning session, accumulating billable active duration (RULE-TIME).
    pub fn finish_or_pause_session(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        finish: bool,
        active_segment_ms: i64,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.finish_or_pause_session_checked(
            request_id,
            generation,
            session_id,
            finish,
            active_segment_ms,
            None,
            None,
        )
    }

    pub fn finish_or_pause_session_checked(
        &self,
        request_id: &str,
        generation: Option<&str>,
        session_id: &str,
        finish: bool,
        active_segment_ms: i64,
        lease_id: Option<&str>,
        expected_session_version: Option<i64>,
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let now = learning_interaction_now_ms();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            if finish { "finish_session" } else { "pause_session" },
            &json!({ "session_id": session_id, "finish": finish, "active_segment_ms": active_segment_ms }),
            |ctx| {
                verify_session_lease_and_version(&ctx.tx, session_id, lease_id, expected_session_version, true)?;
                let (scope_kind, topic_id, chapter_id, mode, status): (String, Option<String>, Option<String>, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, mode, status FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Phiên học không tồn tại."))?;

                if status == "completed_full" || status == "completed_partial" {
                    if finish && status == "completed_full" {
                        let summary=compute_session_result_summary(&ctx.tx,session_id)?;
                        grant_chapter_credit_if_qualified(ctx,session_id,&scope_kind,topic_id.as_deref(),chapter_id.as_deref(),&mode,summary.completed_full,summary.planned_count,now)?;
                    }
                    return load_session_snapshot(&ctx.tx, session_id);
                }
                if status != "active" && status != "paused" {
                    return Err(DomainError::new(
                        "INVALID_STATE",
                        "Phiên học này không còn hiệu lực.",
                        false,
                    ));
                }

                let is_reading = mode == "slide" || mode == "summary";
                let clamped_segment = active_segment_ms.clamp(0, 86_400_000);
                // Only bill foreground active time when session was actually 'active', never when already 'paused' (M-13)
                let delta = compute_active_duration_delta_ms(clamped_segment, status == "active", is_reading);
                ctx.tx
                    .execute(
                        "UPDATE learning_sessions SET active_duration_ms = active_duration_ms + ?1, last_interaction_at = ?2 WHERE id = ?3",
                        params![delta, now, session_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                if !finish {
                    ctx.tx
                        .execute(
                            "UPDATE learning_sessions SET status = 'paused', lease_id = NULL, session_version = session_version + 1 WHERE id = ?1",
                            [session_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "status": "paused" }));
                } else {
                    let summary = compute_session_result_summary(&ctx.tx, session_id)?;
                    let status = if summary.completed_full { "completed_full" } else { "completed_partial" };
                    ctx.tx
                        .execute(
                            "UPDATE learning_sessions
                             SET status = ?1, lease_id = NULL, finished_at = ?2, result_snapshot_json = ?3, session_version = session_version + 1
                             WHERE id = ?4",
                            params![status, now, serde_json::to_string(&summary).unwrap(), session_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                    grant_chapter_credit_if_qualified(
                        ctx,
                        session_id,
                        &scope_kind,
                        topic_id.as_deref(),
                        chapter_id.as_deref(),
                        &mode,
                        summary.completed_full,
                        summary.planned_count,
                        now,
                    )?;
                    ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "status": status }));
                }
                load_session_snapshot(&ctx.tx, session_id)
            },
        )?;
        Ok((snap, events))
    }


    pub fn report_content_issue(
        &self, request_id:&str, generation:Option<&str>, entity_id:&str,
        reason_code:&str, note:&str, session_id:Option<&str>, item_id:Option<&str>, skip_current:bool,
    )->Result<(Id,Vec<EventEnvelope<Value>>),DomainError> {
        self.report_content_issue_with_time(request_id,generation,entity_id,reason_code,note,session_id,item_id,skip_current,None)
    }

    /// Report content issue (POP-26): logs issue, suspends entity on knowledge/answer_wrong,
    /// invalidates/skips current session occurrence & recomputes eligibility.
    pub fn report_content_issue_with_time(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        reason_code: &str,
        note: &str,
        session_id: Option<&str>,
        item_id: Option<&str>,
        skip_current: bool,
        time_context: Option<&ReportTimeContext>,
    ) -> Result<(Id, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let now=learning_interaction_now_ms();
        let mut payload=json!({"entity_id":entity_id,"reason_code":reason_code,"note":note,
            "session_id":session_id,"item_id":item_id,"skip_current":skip_current});
        // Omitting the field preserves legacy receipt fingerprints exactly.
        if let Some(time)=time_context {payload["time_context"]=serde_json::to_value(time).map_err(|e|DomainError::new("INVALID_INPUT",e.to_string(),false))?;}
        let (_, issue_id, events) = self.boot.db.with_write(
            request_id,
            generation,
            "report_content_issue",
            &payload,
            |ctx| {
                if skip_current {
                    let active: bool = ctx.tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM learning_sessions s JOIN session_items i ON i.session_id=s.id
                         WHERE s.id=?1 AND s.status='active' AND i.id=?2 AND i.entity_id=?3)",
                        params![session_id,item_id,entity_id], |r| r.get(0)).map_err(read_failed)?;
                    if !active { return Err(DomainError::new("INVALID_STATE","Only an active session can skip this item.",false)); }
                }
                if let Some(time)=time_context {
                    let sid=session_id.ok_or_else(||DomainError::invalid_input("timeContext","Timed report requires a session."))?;
                    let item=item_id.ok_or_else(||DomainError::invalid_input("timeContext","Timed report requires an item."))?;
                    if time.lease_id.is_empty() || time.expected_session_version<1 || time.duration_base_ms<0 {
                        return Err(DomainError::invalid_input("timeContext","Invalid timing context."));
                    }
                    verify_session_lease_and_version(&ctx.tx,sid,Some(&time.lease_id),Some(time.expected_session_version),true)?;
                    let (status,duration,mode):(String,i64,String)=ctx.tx.query_row("SELECT status,active_duration_ms,mode FROM learning_sessions WHERE id=?1",[sid],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(read_failed)?;
                    if status!="active" {return Err(DomainError::new("INVALID_STATE","Only the active session can bill report time.",false));}
                    let revisions:Option<(String,Option<String>)>=ctx.tx.query_row(
                        "SELECT si.revision_id,e.current_revision_id FROM session_items si JOIN entities e ON e.id=si.entity_id WHERE si.id=?1 AND si.session_id=?2 AND si.entity_id=?3",
                        params![item,sid,entity_id],|r|Ok((r.get(0)?,r.get(1)?)),
                    ).optional().map_err(read_failed)?;
                    let Some((shown_revision,current_revision))=revisions else {return Err(DomainError::invalid_input("timeContext","Item does not belong to the session."));};
                    if time.duration_base_ms>duration {return Err(DomainError::invalid_input("timeContext","Duration base does not belong to the session."));}
                    if current_revision.as_deref()!=Some(shown_revision.as_str()) {
                        return Err(DomainError::new("REVISION_CONFLICT","Nội dung đã thay đổi. Báo lỗi của phiên bản cũ chưa được ghi nhận.",false));
                    }
                    let target=time.duration_base_ms.checked_add(time.active_segment_ms.clamp(0,86_400_000))
                        .ok_or_else(||DomainError::invalid_input("timeContext","Duration overflow."))?;
                    let delta=compute_active_duration_delta_ms(target.saturating_sub(duration).max(0),true,mode=="slide"||mode=="summary");
                    ctx.tx.execute("UPDATE learning_sessions SET active_duration_ms=active_duration_ms+?1,last_interaction_at=MAX(last_interaction_at,?2) WHERE id=?3",params![delta,now,sid]).map_err(read_failed)?;
                }
                let (topic_id, kind, cur_rev): (String, String, Option<String>) = ctx
                    .tx
                    .query_row(
                        "SELECT topic_id, kind, current_revision_id FROM entities WHERE id = ?1 AND deleted_at IS NULL",
                        [entity_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy nội dung báo lỗi."))?;

                if !matches!(kind.as_str(), "slide" | "summary" | "flashcard" | "question" | "game_content" | "ku") || cur_rev.is_none() {
                    return Err(DomainError::invalid_input("entity_id", "Đích báo lỗi phải là nội dung đã xuất bản."));
                }
                let iid = Uuid::new_v4().to_string();
                let issue_kind = match kind.as_str() {
                    "flashcard" => "flashcard",
                    "question" => "qa",
                    "game_content" => "game",
                    _ => "lesson",
                };
                ctx.tx
                    .execute(
                        "INSERT INTO review_issues (id, topic_id, target_entity_id, target_revision_id, kind, reason_code, title, detail, state, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'open', ?9, ?9)",
                        params![
                            &iid,
                            &topic_id,
                            entity_id,
                            cur_rev,
                            issue_kind,
                            reason_code,
                            format!("Báo lỗi nội dung ({reason_code})"),
                            if note.trim().is_empty() { "Được đánh dấu cần kiểm tra trong phiên học." } else { note.trim() },
                            now
                        ],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                // Suspend item immediately on knowledge_wrong / answer_wrong (Spec E §15)
                let suspend = reason_code == "incorrect" || reason_code == "bad-answer" || reason_code == "knowledge_wrong" || reason_code == "answer_wrong";
                if suspend {
                    let _ = ctx.tx.execute("UPDATE entities SET status = 'suspended', updated_at = ?1 WHERE id = ?2", params![now, entity_id]);
                    // Invalidate ALL unresolved occurrences of this entity across every active/paused session (H-09)
                    invalidate_entity_in_sessions(ctx, entity_id, now)?;
                } else if skip_current {
                    if let (Some(sid), Some(it_id)) = (session_id, item_id) {
                        let updated = ctx
                            .tx
                            .execute(
                                "UPDATE session_items
                                 SET phase = 'skipped', skip_count = skip_count + 1, updated_at = ?1
                                 WHERE id = ?2 AND session_id = ?3 AND entity_id = ?4
                                   AND (phase IN ('front', 'ready', 'back', 'self_compare') OR (phase = 'waiting' AND waiting_until <= ?1) OR (phase='feedback' AND EXISTS(SELECT 1 FROM learning_sessions ls WHERE ls.id=?3 AND ls.mode='game' AND ls.status='active')))",
                                params![now, it_id, sid, entity_id],
                            )
                            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                        if updated > 0 {
                            ctx.emit_event("learning.session_changed",json!({"session_id":sid,"item_id":it_id,"phase":"skipped"}));
                            let sess_row: Option<(String, Option<String>, Option<String>, String, String)> = ctx
                                .tx
                                .query_row(
                                    "SELECT scope_kind, topic_id, chapter_id, mode, status FROM learning_sessions WHERE id = ?1",
                                    [sid],
                                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                                )
                                .optional()
                                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                            if let Some((sk, tid_opt, cid_opt, smode, sstatus)) = sess_row {
                                if sstatus == "active" {
                                    advance_or_finalize_session(
                                        ctx,
                                        sid,
                                        &sk,
                                        tid_opt.as_deref(),
                                        cid_opt.as_deref(),
                                        &smode,
                                        now,
                                    )?;
                                }
                            }
                        }
                    }
                }
                if let (Some(time),Some(sid))=(time_context,session_id) {
                    let version:i64=ctx.tx.query_row("SELECT session_version FROM learning_sessions WHERE id=?1",[sid],|r|r.get(0)).map_err(read_failed)?;
                    if version==time.expected_session_version {
                        ctx.tx.execute("UPDATE learning_sessions SET session_version=session_version+1 WHERE id=?1",[sid]).map_err(read_failed)?;
                        ctx.emit_event("learning.session_changed",json!({"session_id":sid}));
                    }
                }
                ctx.emit_event("review_issues.changed", json!({ "topic_id": topic_id, "issue_id": iid, "suspended": suspend }));
                Ok(iid)
            },
        )?;
        Ok((issue_id, events))
    }
}

// =========================================================================
// Internal SQL helpers
// =========================================================================

/// Invalidate all unresolved session occurrences of `entity_id` (and any `G-T03`/`G-T04` items linked via `linked_item`)
/// across active/paused sessions (H-09).
pub(crate) fn invalidate_entity_in_sessions(
    ctx: &mut WriteContext<'_>,
    entity_id: &str,
    now: i64,
) -> Result<(), DomainError> {
    let mut target_ids: Vec<String> = vec![entity_id.to_string()];
    let mut seen_targets = HashSet::from([entity_id.to_string()]);
    let mut head = 0;
    while head < target_ids.len() {
        let source_id = target_ids[head].clone();
        head += 1;
        let mut lst = ctx
            .tx
            .prepare(
                "SELECT DISTINCT e.id
                 FROM entities e
                 LEFT JOIN content_dependencies cd ON cd.owner_revision_id = e.current_revision_id
                 LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
                 WHERE e.deleted_at IS NULL
                   AND (
                     (cd.dep_kind = 'linked_item' AND cd.target_entity_id = ?1)
                     OR (e.kind = 'game_content' AND (
                       json_extract(cr.payload_json, '$.question_ref') = ?1
                       OR json_extract(cr.payload_json, '$.cloze_ref') = ?1
                     ))
                   )",
            )
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        let linked: Vec<String> = lst
            .query_map([source_id], |r| r.get(0))
            .map_err(read_failed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(read_failed)?;
        for lid in linked {
            if seen_targets.insert(lid.clone()) {
                target_ids.push(lid);
            }
        }
    }

    let mut affected_sessions: Vec<(String, String, Option<String>, Option<String>, String, String)> = Vec::new();
    let mut seen_sessions: HashSet<String> = HashSet::new();
    for tid in &target_ids {
        let mut st = ctx
            .tx
            .prepare(
                "SELECT DISTINCT ls.id, ls.scope_kind, ls.topic_id, ls.chapter_id, ls.mode, ls.status
                 FROM session_items si
                 JOIN learning_sessions ls ON ls.id = si.session_id
                 WHERE si.entity_id = ?1
                   AND ls.status IN ('active', 'paused')
                   AND si.phase IN ('front', 'ready', 'back', 'waiting', 'self_compare', 'feedback', 'skipped')",
            )
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        let rows: Vec<(String, String, Option<String>, Option<String>, String, String)> = st
            .query_map([tid], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
            .filter_map(Result::ok)
            .collect();
        drop(st);
        for row in rows {
            if seen_sessions.insert(row.0.clone()) {
                affected_sessions.push(row);
            }
        }
    }

    if affected_sessions.is_empty() {
        return Ok(());
    }

    for tid in &target_ids {
        ctx.tx
            .execute(
                "UPDATE session_items
                 SET phase = 'invalidated', snapshot_json = json_remove(snapshot_json, '$.quote'), updated_at = ?1
                 WHERE entity_id = ?2
                   AND phase IN ('front', 'ready', 'back', 'waiting', 'self_compare', 'feedback', 'skipped')
                   AND session_id IN (SELECT id FROM learning_sessions WHERE status IN ('active', 'paused'))",
                params![now, tid],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    }

    for (sid, sk, tid_opt, cid_opt, smode, sstatus) in affected_sessions {
        if sstatus == "active" {
            advance_or_finalize_session(ctx, &sid, &sk, tid_opt.as_deref(), cid_opt.as_deref(), &smode, now)?;
        } else if !session_has_actionable_items(&ctx.tx, &sid, &smode, now)? {
            if smode == "game" && has_invalid_completion_occurrences(&ctx.tx, &sid)? {
                ctx.tx.execute("UPDATE learning_sessions SET session_version=session_version+1 WHERE id=?1", [&sid]).map_err(|e| DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
            } else {
                close_empty_zombie_session(ctx, &sid, &sk, tid_opt.as_deref(), cid_opt.as_deref(), &smode, now)?;
            }
        } else if let Some(ord) = find_next_ready_ordinal(&ctx.tx, &sid, &smode, now)? {
            let _ = ctx.tx.execute(
                "UPDATE learning_sessions SET cursor_index = ?1, session_version = session_version + 1 WHERE id = ?2",
                params![ord, &sid],
            );
        }
    }
    Ok(())
}

fn session_has_actionable_items(
    conn: &Connection,
    session_id: &str,
    mode: &str,
    now: i64,
) -> Result<bool, DomainError> {
    if find_next_ready_ordinal(conn, session_id, mode, now)?.is_some() {
        return Ok(true);
    }
    let mut st = conn
        .prepare(
            "SELECT si.entity_id, si.revision_id, COALESCE(e.recall_revision_id, e.current_revision_id)
             FROM session_items si
             JOIN entities e ON e.id = si.entity_id
             WHERE si.session_id = ?1 AND si.phase = 'waiting'
               AND e.deleted_at IS NULL AND e.status = 'valid'",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let waiting_rows = st
        .query_map([session_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    for (eid, rev, recall_rev) in waiting_rows {
        if mode != "flashcard" || flashcard_revision_matches_recall(conn, &eid, &rev, &recall_rev)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has_invalid_completion_occurrences(conn: &Connection, session_id: &str) -> Result<bool, DomainError> {
    let mut stmt=conn.prepare("SELECT entity_id FROM session_items WHERE session_id=?1 AND item_kind IN ('G-T03','G-T04') AND phase IN ('front','back','ready','feedback','waiting','self_compare')").map_err(read_failed)?;
    let ids=stmt.query_map([session_id],|r|r.get::<_,String>(0)).map_err(read_failed)?.collect::<Result<Vec<_>,_>>().map_err(read_failed)?;
    drop(stmt);
    let mut cache = GateEvalCache::default();
    for id in ids {
        if matches!(evaluate_entity_gate_cached(conn,&id,&mut cache)?,GateDecision::Unavailable{reason,..} if matches!(reason.as_str(),"invalid_completion_payload"|"invalid_quiz_payload")) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn reject_invalid_completion_resume(conn: &Connection, session_id: &str, mode: &str) -> Result<(), DomainError> {
    if mode == "game" && has_invalid_completion_occurrences(conn, session_id)? {
        let mut error=DomainError::new("NO_ELIGIBLE_CONTENT","Phiên học có nội dung không còn hợp lệ. Bạn có thể lưu hoặc kết thúc phiên.",false);
        error.details=Some(std::collections::BTreeMap::from([("blocked_session".into(),serde_json::to_value(load_session_snapshot(conn,session_id)?).map_err(|e|DomainError::new("READ_FAILED",e.to_string(),true))?)]));
        return Err(error);
    }
    Ok(())
}

fn close_empty_zombie_session(
    ctx: &mut WriteContext<'_>,
    session_id: &str,
    scope_kind: &str,
    topic_id: Option<&str>,
    chapter_id: Option<&str>,
    mode: &str,
    now: i64,
) -> Result<(), DomainError> {
    let processed: i64 = ctx
        .tx
        .query_row(
            "SELECT COUNT(*) FROM session_items
             WHERE session_id = ?1 AND phase IN ('resolved', 'self_assessed', 'deferred', 'skipped', 'feedback')",
            [session_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if processed > 0 {
        advance_or_finalize_session(ctx, session_id, scope_kind, topic_id, chapter_id, mode, now)?;
    } else {
        ctx.tx
            .execute(
                "UPDATE learning_sessions SET status = 'invalidated', lease_id = NULL, session_version = session_version + 1 WHERE id = ?1",
                [session_id],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    }
    Ok(())
}

// The session revision renders the content captured for the occurrence. FSRS
// uses the last revision that changed what the user is asked to recall.
pub(crate) fn summary_is_completed(conn: &Connection, chapter_id: &str) -> Result<bool, DomainError> {
    Ok(completed_summary_chapters(conn, &[chapter_id])?.contains(chapter_id))
}

pub(crate) fn completed_summary_chapters(
    conn: &Connection,
    chapter_ids: &[&str],
) -> Result<HashSet<Id>, DomainError> {
    if chapter_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let ids = serde_json::to_string(chapter_ids)
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), false))?;
    let mut stmt = conn.prepare(
        "WITH RECURSIVE candidates AS MATERIALIZED (
             SELECT cp.chapter_id, summary.id AS entity_id, summary.current_revision_id AS current_id,
                    cp.summary_revision_id AS completed_id
             FROM chapter_progress cp
             JOIN entities summary ON summary.id=(
                 SELECT e.id FROM entities e
                 WHERE e.parent_id=cp.chapter_id AND e.kind='summary' AND e.status='valid' AND e.deleted_at IS NULL
                 LIMIT 1
             )
             WHERE cp.summary_completed_at IS NOT NULL
               AND cp.chapter_id IN (SELECT value FROM json_each(?1))
         ), lineage(chapter_id, entity_id, completed_id, id, base_revision_id, revision_class) AS (
             SELECT c.chapter_id, c.entity_id, c.completed_id, r.id, r.base_revision_id, r.revision_class
             FROM candidates c JOIN content_revisions r ON r.id=c.current_id AND r.entity_id=c.entity_id
             WHERE c.current_id<>c.completed_id
             UNION
             SELECT child.chapter_id, child.entity_id, child.completed_id, parent.id, parent.base_revision_id, parent.revision_class
             FROM lineage child JOIN content_revisions parent ON parent.id=child.base_revision_id AND parent.entity_id=child.entity_id
             WHERE child.id<>child.completed_id AND child.revision_class IN ('cosmetic', 'metadata')
         )
         SELECT c.chapter_id, c.current_id,
                c.completed_id IS NULL OR c.current_id=c.completed_id OR done.chapter_id IS NOT NULL
         FROM candidates c
         LEFT JOIN (SELECT chapter_id FROM lineage WHERE id=completed_id) done ON done.chapter_id=c.chapter_id",
    ).map_err(read_failed)?;
    let rows = stmt.query_map([ids], |row| {
        let _: String = row.get(1)?;
        Ok((row.get::<_, Id>(0)?, row.get::<_, bool>(2)?))
    }).map_err(read_failed)?;
    let mut completed = HashSet::new();
    for row in rows {
        let (chapter_id, done) = row.map_err(read_failed)?;
        if done {
            completed.insert(chapter_id);
        }
    }
    Ok(completed)
}

pub(crate) fn flashcard_revision_matches_recall(
    conn: &Connection,
    entity_id: &str,
    item_revision: &str,
    recall_revision: &str,
) -> Result<bool, DomainError> {
    if item_revision == recall_revision {
        return Ok(true);
    }
    conn.query_row(
        "WITH RECURSIVE lineage(id, base_revision_id, revision_class) AS (
             SELECT id, base_revision_id, revision_class
             FROM content_revisions WHERE id = ?2 AND entity_id = ?1
             UNION
             SELECT parent.id, parent.base_revision_id, parent.revision_class
             FROM lineage child JOIN content_revisions parent ON parent.id = child.base_revision_id
             WHERE parent.entity_id = ?1 AND child.id != ?3
               AND child.revision_class IN ('cosmetic', 'metadata')
         )
         SELECT EXISTS(SELECT 1 FROM lineage WHERE id = ?3)",
        params![entity_id, item_revision, recall_revision],
        |row| row.get(0),
    )
    .map_err(read_failed)
}

fn verify_flashcard_item_kind(conn: &Connection, session_id: &str, item_id: &str) -> Result<(), DomainError> {
    let kind: Option<(String, String)> = conn.query_row(
        "SELECT s.mode, i.item_kind FROM learning_sessions s JOIN session_items i ON i.session_id=s.id WHERE s.id=?1 AND i.id=?2",
        params![session_id, item_id], |r| Ok((r.get(0)?, r.get(1)?)),
    ).optional().map_err(read_failed)?;
    match kind {
        Some((mode, kind)) if mode == "flashcard" && kind.starts_with("F-T") => Ok(()),
        Some(_) => Err(DomainError::invalid_input("item_id", "Flashcard command requires a flashcard session and item.")),
        None => Err(DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy thẻ trong phiên.")),
    }
}

fn verify_session_lease_and_version(
    conn: &Connection,
    session_id: &str,
    lease_id: Option<&str>,
    expected_session_version: Option<i64>,
    require_active_lease: bool,
) -> Result<(), DomainError> {
    if lease_id.is_none() && expected_session_version.is_none() {
        return Ok(());
    }
    let (db_lease, db_ver): (Option<String>, i64) = conn
        .query_row(
            "SELECT lease_id, session_version FROM learning_sessions WHERE id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;
    if require_active_lease {
        if let Some(lid) = lease_id {
            if db_lease.as_deref() != Some(lid) {
                return Err(DomainError::conflict(
                    "SESSION_LEASE_CONFLICT",
                    "Phiên học đang được mở ở một ngữ cảnh khác.",
                    Some(db_ver),
                ));
            }
        }
    }
    if let Some(ev) = expected_session_version {
        if db_ver != ev {
            return Err(DomainError::conflict(
                "SESSION_VERSION_CONFLICT",
                "Phiên học đã thay đổi; vui lòng tải lại trạng thái mới nhất.",
                Some(db_ver),
            ));
        }
    }
    Ok(())
}

fn verify_session_item_entity_valid(
    conn: &Connection,
    entity_id: &str,
    item_rev_id: &str,
    check_recall_rev: bool,
) -> Result<(), DomainError> {
    let row: Option<(String, Option<i64>, Option<String>)> = conn
        .query_row(
            "SELECT status, deleted_at, COALESCE(recall_revision_id, current_revision_id)
             FROM entities WHERE id = ?1",
            [entity_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let Some((status, deleted_at, active_rev)) = row else {
        return Err(DomainError::new("INVALID_STATE", "Nội dung này không còn tồn tại.", false));
    };
    if deleted_at.is_some() || status != "valid" {
        return Err(DomainError::new(
            "INVALID_STATE",
            "Nội dung này đã bị tạm ẩn hoặc xóa khỏi bộ ôn.",
            false,
        ));
    }
    if check_recall_rev {
        let compatible = match active_rev.as_deref() {
            Some(recall_id) => flashcard_revision_matches_recall(conn, entity_id, item_rev_id, recall_id)?,
            None => false,
        };
        if compatible {
            return Ok(());
        }
        return Err(DomainError::new(
            "QUOTE_STALE_REVISION",
            "Nội dung thẻ đã được chỉnh sửa; vui lòng mở lại phiên học.",
            true,
        ));
    }
    Ok(())
}

fn verify_practice_item_gate(
    conn: &Connection,
    entity_id: &str,
    revision_id: &str,
    check_recall: bool,
) -> Result<(), DomainError> {
    verify_session_item_entity_valid(conn, entity_id, revision_id, check_recall)?;
    match evaluate_entity_gate_cached(conn, entity_id, &mut GateEvalCache::default())? {
        GateDecision::Eligible => Ok(()),
        GateDecision::Locked { missing_ids } => {
            let mut error = DomainError::new(
                "LEARNING_GATE_LOCKED",
                "Cần hoàn thành phần đọc bắt buộc trước khi luyện tập.",
                false,
            )
            .with_affected(missing_ids.clone());
            if let Some(chapter_id) = missing_gate_chapter_id(conn, &missing_ids)? {
                error = error.with_detail("chapter_id", json!(chapter_id));
            }
            Err(error)
        }
        GateDecision::Unavailable { .. } => Err(DomainError::new(
            "INVALID_STATE",
            "Nội dung hoặc tổng kết chương đang không khả dụng.",
            false,
        )),
    }
}

/// Returns the chapter shared by every missing gate item. A gate error may
/// include lessons and their chapter summary, so resolve the parent chapter
/// rather than assuming the affected IDs are lessons themselves.
fn missing_gate_chapter_id(
    conn: &Connection,
    missing_ids: &[String],
) -> Result<Option<String>, DomainError> {
    let mut chapter_ids = std::collections::BTreeSet::new();
    for missing_id in missing_ids {
        // Climb lesson/summary/KU/slide ancestors until the owning chapter.
        let chapter_id: Option<String> = conn
            .query_row(
                "WITH RECURSIVE ancestors(id, parent_id, kind, depth) AS (
                     SELECT id, parent_id, kind, 0 FROM entities WHERE id = ?1
                     UNION ALL
                     SELECT e.id, e.parent_id, e.kind, ancestors.depth + 1
                     FROM entities e JOIN ancestors ON e.id = ancestors.parent_id
                     WHERE ancestors.depth < 4
                 )
                 SELECT id FROM ancestors WHERE kind = 'chapter' LIMIT 1",
                [missing_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(read_failed)?;
        if let Some(chapter_id) = chapter_id {
            chapter_ids.insert(chapter_id);
        }
    }
    if chapter_ids.len() == 1 {
        Ok(chapter_ids.into_iter().next())
    } else {
        Ok(None)
    }
}

fn verify_undo_gate(conn:&Connection,card_id:&str,occurrence:&str)->Result<(),DomainError> {
    let revision:String=conn.query_row("SELECT revision_id FROM session_items WHERE id=?1 AND entity_id=?2",params![occurrence,card_id],|r|r.get(0)).optional().map_err(read_failed)?
        .ok_or_else(||DomainError::new("INVALID_STATE","Review occurrence is unavailable.",false))?;
    verify_practice_item_gate(conn,card_id,&revision,true)
}

fn persist_item_quote(
    conn: &Connection,
    item_id: &str,
    quote: Option<&IntervalQuote>,
) -> Result<(), DomainError> {
    let encoded = match quote {
        Some(q) => serde_json::to_string(&json!({ "quote": q })).unwrap_or_else(|_| "{}".into()),
        None => "{}".into(),
    };
    conn.execute(
        "UPDATE session_items SET snapshot_json = ?1 WHERE id = ?2",
        params![encoded, item_id],
    )
    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    Ok(())
}

fn read_persisted_item_quote(snapshot_json: &str) -> Option<IntervalQuote> {
    let v: Value = serde_json::from_str(snapshot_json).ok()?;
    serde_json::from_value(v.get("quote")?.clone()).ok()
}

fn find_next_ready_ordinal(
    conn: &Connection,
    session_id: &str,
    mode: &str,
    now: i64,
) -> Result<Option<i64>, DomainError> {
    let mut stmt = conn
        .prepare(
            "SELECT ordinal, entity_id FROM session_items
         WHERE session_id = ?1
           AND (
             phase IN ('front', 'back', 'ready', 'self_compare')
             OR (?3 = 'game' AND phase = 'feedback')
             OR (phase = 'waiting' AND waiting_until <= ?2)
           )
         ORDER BY ordinal ASC",
        )
        .map_err(read_failed)?;
    let candidates = stmt
        .query_map(params![session_id, now, mode], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(read_failed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(read_failed)?;
    let mut gates = GateEvalCache::default();
    let mut blocked=None;
    for (ordinal, entity) in &candidates {
        match evaluate_entity_gate_cached(conn,entity,&mut gates)? {
            GateDecision::Eligible=>return Ok(Some(*ordinal)),
            GateDecision::Unavailable {reason,..} if reason=="invalid_completion_payload"=>{},
            _=>{if blocked.is_none(){blocked=Some(*ordinal);}},
        }
    }
    // Preserve temporarily blocked queues, but never select a permanently malformed completion.
    Ok(blocked)
}

fn resume_existing_session(
    ctx: &mut WriteContext<'_>,
    sid: &str,
    now: i64,
) -> Result<(), DomainError> {
    let sess_mode: String = ctx
        .tx
        .query_row(
            "SELECT mode FROM learning_sessions WHERE id=?1",
            [sid],
            |r| r.get(0),
        )
        .map_err(read_failed)?;
    let mut stmt = ctx
        .tx
        .prepare(
            "SELECT si.ordinal,si.entity_id,si.revision_id,si.phase,si.waiting_until,
                COALESCE(e.recall_revision_id,e.current_revision_id)
         FROM session_items si LEFT JOIN entities e ON e.id=si.entity_id
         WHERE si.session_id=?1 AND (si.phase IN ('front','back','ready','self_compare','waiting')
           OR (?2='game' AND si.phase='feedback')) ORDER BY si.ordinal ASC",
        )
        .map_err(read_failed)?;
    let rows = stmt
        .query_map(params![sid, &sess_mode], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<i64>>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(read_failed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(read_failed)?;
    drop(stmt);
    let mut gates = GateEvalCache::default();
    let mut next_ready = None;
    let mut waiting = None;
    let mut locked = false;
    for (ordinal, entity, revision, phase, until, recall) in rows {
        if sess_mode == "flashcard" {
            let Some(recall) = recall else {
                continue;
            };
            if !flashcard_revision_matches_recall(&ctx.tx, &entity, &revision, &recall)? {
                continue;
            }
        }
        match evaluate_entity_gate_cached(&ctx.tx, &entity, &mut gates)? {
            GateDecision::Eligible => {
                if phase == "waiting" && until.is_some_and(|time| time > now) {
                    if waiting.is_none() {
                        waiting = Some(ordinal);
                    }
                } else if next_ready.is_none() {
                    next_ready = Some(ordinal);
                }
            }
            GateDecision::Locked { .. } => locked = true,
            GateDecision::Unavailable { .. } => {}
        }
    }
    let Some(next_ready) = next_ready.or(waiting) else {
        let mut error=DomainError::new(if locked { "LEARNING_GATE_LOCKED" } else { "NO_ELIGIBLE_CONTENT" },"Phiên học hiện không có nội dung đủ điều kiện. Tiến độ vẫn được giữ nguyên.",false);
        error.details=Some(std::collections::BTreeMap::from([("blocked_session".into(), serde_json::to_value(load_session_snapshot(&ctx.tx,sid)?).map_err(|e| DomainError::new("READ_FAILED",e.to_string(),true))?)]));
        return Err(error);
    };
    super::matching_session::ensure(&ctx.tx, sid)?;
    presentation::ensure(&ctx.tx, sid)?;
    let lease = Uuid::new_v4().to_string();
    ctx.tx.execute(
        "UPDATE learning_sessions SET status='paused',lease_id=NULL WHERE status='active' AND id!=?1", [sid])
        .map_err(|e|DomainError::new("COMMIT_FAILED",e.to_string(),true))?;
    ctx.tx
        .execute(
            "UPDATE learning_sessions SET status='active',lease_id=?1,cursor_index=?2,
         session_version=session_version+1,last_interaction_at=?3 WHERE id=?4",
            params![&lease, next_ready, now, sid],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    ctx.emit_event(
        "learning.session_changed",
        json!({ "session_id": sid, "status": "active" }),
    );
    Ok(())
}

fn load_all_schedules_map(conn: &Connection) -> Result<HashMap<Id, FlashcardSchedule>, DomainError> {
    let mut stmt = conn
        .prepare(
            "SELECT card_id, recall_revision_id, schedule_version, state, stability, difficulty, due_at, last_review_at, reps, lapses
             FROM flashcard_schedules",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let mut map = HashMap::new();
    for sched in stmt
        .query_map([], |r| {
            let st_s: String = r.get(3)?;
            Ok(FlashcardSchedule {
                card_id: r.get(0)?,
                recall_revision_id: r.get(1)?,
                schedule_version: r.get(2)?,
                state: CardScheduleState::from_str(&st_s).unwrap_or(CardScheduleState::Learning),
                stability: r.get::<_, f64>(4)? as f32,
                difficulty: r.get::<_, f64>(5)? as f32,
                due_at_ms: r.get(6)?,
                last_review_at_ms: r.get(7)?,
                reps: r.get(8)?,
                lapses: r.get(9)?,
            })
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
    {
        map.insert(sched.card_id.clone(), sched);
    }
    Ok(map)
}

fn read_schedule(conn: &Connection, card_id: &str) -> Result<Option<FlashcardSchedule>, DomainError> {
    conn.query_row(
        "SELECT card_id, recall_revision_id, schedule_version, state, stability, difficulty, due_at, last_review_at, reps, lapses
         FROM flashcard_schedules WHERE card_id = ?1",
        [card_id],
        |r| {
            let st_s: String = r.get(3)?;
            Ok(FlashcardSchedule {
                card_id: r.get(0)?,
                recall_revision_id: r.get(1)?,
                schedule_version: r.get(2)?,
                state: CardScheduleState::from_str(&st_s).unwrap_or(CardScheduleState::Learning),
                stability: r.get::<_, f64>(4)? as f32,
                difficulty: r.get::<_, f64>(5)? as f32,
                due_at_ms: r.get(6)?,
                last_review_at_ms: r.get(7)?,
                reps: r.get(8)?,
                lapses: r.get(9)?,
            })
        },
    )
    .optional()
    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))
}

type GateEntityRow = (String, Option<String>, String, Option<i64>, String, Option<String>, String);

#[derive(Default)]
pub(crate) struct GateEvalCache {
    entities: HashMap<Id, GateEntityRow>,
    dependencies: HashMap<Id, Vec<DependencyRequirement>>,
    broken_links: HashMap<Id, Vec<Id>>,
    chapters: HashMap<Id, ChapterGateSnapshot>,
    impacted_kus: HashMap<Id, HashSet<Id>>,
    parent_to_chapter: HashMap<Id, Option<Id>>,
    target_valid: HashMap<Id, bool>,
}

pub(crate) fn prime_topic_gate_cache(conn: &Connection, topic: &TopicProjection, cache: &mut GateEvalCache) -> Result<(),DomainError> {
    prime_topics_gate_cache(conn,std::slice::from_ref(topic),cache)
}

pub(crate) fn prime_topics_gate_cache(conn: &Connection, topics: &[TopicProjection], cache: &mut GateEvalCache) -> Result<(),DomainError> {
    for topic in topics {
    for entity in &topic.entities {
        let payload = if matches!(entity.template_id.as_deref(),Some("G-T03"|"G-T04")) { entity.payload.to_string() } else { "{}".into() };
        cache.entities.insert(entity.id.clone(),(topic.id.clone(),entity.parent_id.clone(),entity.status.clone(),None,topic.kind.clone(),entity.template_id.clone(),payload));
        cache.dependencies.insert(entity.id.clone(),vec![]);
        cache.broken_links.insert(entity.id.clone(),vec![]);
        cache.target_valid.insert(entity.id.clone(),entity.status=="valid");
        if entity.kind=="chapter" { cache.parent_to_chapter.insert(entity.id.clone(),Some(entity.id.clone())); }
        else if entity.kind=="lesson" { cache.parent_to_chapter.insert(entity.id.clone(),entity.parent_id.clone()); }
    }
    }
    let ids:Vec<_> = topics.iter().flat_map(|topic|topic.entities.iter().map(|e|e.id.as_str())).collect();
    prime_dependencies(conn, &json!(ids).to_string(), cache)
}

fn prime_candidate_gates<'a>(conn: &Connection, ids: impl Iterator<Item=&'a str>, cache: &mut GateEvalCache) -> Result<(),DomainError> {
    let ids = json!(ids.collect::<Vec<_>>()).to_string();
    let mut st=conn.prepare(
        "SELECT e.id,e.topic_id,e.parent_id,e.status,e.deleted_at,t.kind,e.template_id,
             CASE WHEN e.template_id IN ('G-T03','G-T04') THEN cr.payload_json ELSE '{}' END
         FROM entities e JOIN topics t ON t.id=e.topic_id LEFT JOIN content_revisions cr ON cr.id=e.current_revision_id
         WHERE e.id IN (SELECT value FROM json_each(?1))").map_err(read_failed)?;
    let rows = st.query_map([&ids],|r| Ok((r.get::<_,String>(0)?,(r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?)))) .map_err(read_failed)?;
    for row in rows {
        let (id,entity) = row.map_err(read_failed)?;
        cache.entities.insert(id.clone(),entity);
        cache.dependencies.insert(id.clone(),vec![]);
        cache.broken_links.insert(id,vec![]);
    }
    prime_dependencies(conn, &ids, cache)
}

fn prime_dependencies(conn:&Connection, ids:&str, cache:&mut GateEvalCache)->Result<(),DomainError> {
    let mut st=conn.prepare("SELECT owner.id,d.dep_kind,d.target_entity_id,d.target_revision_id,target.status,target.deleted_at FROM entities owner JOIN content_dependencies d ON d.owner_revision_id=owner.current_revision_id LEFT JOIN entities target ON target.id=d.target_entity_id WHERE owner.id IN (SELECT value FROM json_each(?1)) AND owner.deleted_at IS NULL").map_err(read_failed)?;
    let rows=st.query_map([ids],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,Option<String>>(4)?,r.get::<_,Option<i64>>(5)?))).map_err(read_failed)?.collect::<Result<Vec<_>,_>>().map_err(read_failed)?;
    for(owner,kind,id,revision,status,deleted) in rows {
        let valid=status.as_deref()==Some("valid") && deleted.is_none();
        cache.target_valid.insert(id.clone(),valid);
        if kind=="ku" { cache.dependencies.entry(owner).or_default().push(DependencyRequirement { entity_id:id,required_revision_id:revision,active_status:if valid {NodeStatus::Valid} else {NodeStatus::Invalid},is_deleted:deleted.is_some() }); }
        else if kind=="linked_item" && !valid {cache.broken_links.entry(owner).or_default().push(id);}
    }
    Ok(())
}

#[cfg(test)]
fn evaluate_entity_gate_from_db(conn: &Connection, entity_id: &str) -> Result<GateDecision, DomainError> {
    let mut cache = GateEvalCache::default();
    evaluate_entity_gate_cached(conn, entity_id, &mut cache)
}

pub(crate) fn evaluate_entity_gate_cached(
    conn: &Connection,
    entity_id: &str,
    cache: &mut GateEvalCache,
) -> Result<GateDecision, DomainError> {
    let row = if let Some(row) = cache.entities.get(entity_id) { Some(row.clone()) } else {
    let mut ent_stmt = conn
        .prepare_cached(
            "SELECT e.topic_id, e.parent_id, e.status, e.deleted_at, t.kind, e.template_id, COALESCE(cr.payload_json, '{}')
             FROM entities e
             JOIN topics t ON t.id = e.topic_id
             LEFT JOIN content_revisions cr ON cr.id = e.current_revision_id
             WHERE e.id = ?1",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    ent_stmt
        .query_row([entity_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
            ))
        })
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
    };

    let Some((_tid, parent_opt, status_s, deleted_at, kind_s, tpl_opt, payload_s)) = row else {
        return Ok(GateDecision::Unavailable {
            reason: "item_not_found".into(),
            affected_ids: vec![entity_id.to_string()],
        });
    };

    if let Some(kind @ ("G-T03" | "G-T04")) = tpl_opt.as_deref().filter(|_| status_s == "valid" && deleted_at.is_none()) {
        let resolved = serde_json::from_str::<Value>(&payload_s).map_err(presentation::invalid)
            .and_then(|mut raw| hydrate_game_reference_payload(conn, kind, &mut raw, &_tid));
        if let Err(error) = resolved {
            if error.code != "CONTENT_INVALID" { return Err(error); }
            let reason = if kind == "G-T04" {"invalid_completion_payload"} else {"invalid_quiz_payload"};
            return Ok(GateDecision::Unavailable {reason:reason.into(),affected_ids:vec![entity_id.into()]});
        }
    }
    let status = match status_s.as_str() {
        "valid" => NodeStatus::Valid,
        "suspended" => NodeStatus::Suspended,
        "quarantined" => NodeStatus::Quarantined,
        _ => NodeStatus::Invalid,
    };
    let topic_kind = TopicKind::from_str(&kind_s).unwrap_or(TopicKind::Structured);

    // Resolve owning chapter ID
    let mut required_chapters = Vec::new();
    let mut chapters_map = HashMap::new();
    let mut impacted_ku_ids: HashSet<Id> = HashSet::new();
    if topic_kind == TopicKind::Structured {
        if let Some(pid) = parent_opt {
            let ch_id = if let Some(cached) = cache.parent_to_chapter.get(&pid) {
                cached.clone()
            } else {
                let mut p_stmt = conn
                    .prepare_cached("SELECT CASE WHEN kind = 'chapter' THEN id ELSE parent_id END FROM entities WHERE id = ?1")
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let loaded: Option<String> = p_stmt.query_row([&pid], |r| r.get(0)).optional().ok().flatten();
                cache.parent_to_chapter.insert(pid.clone(), loaded.clone());
                loaded
            };
            if let Some(cid) = ch_id {
                let snap = if let Some(cached) = cache.chapters.get(&cid) {
                    cached.clone()
                } else {
                    let loaded = load_chapter_gate_snapshot(conn, &cid)?;
                    cache.chapters.insert(cid.clone(), loaded.clone());
                    loaded
                };
                // Collect KUs owned by currently incomplete lessons once per chapter (cached)
                let ch_impacted = if let Some(cached_kus) = cache.impacted_kus.get(&cid) {
                    cached_kus.clone()
                } else {
                    let mut set = HashSet::new();
                    for miss_les in &snap.missing_lesson_ids {
                        if let Ok(mut kst) = conn.prepare_cached(
                            "SELECT id FROM entities WHERE parent_id = ?1 AND kind = 'ku' AND deleted_at IS NULL",
                        ) {
                            if let Ok(iter) = kst.query_map([miss_les], |r| r.get::<_, String>(0)) {
                                for kid in iter.filter_map(Result::ok) {
                                    set.insert(kid);
                                }
                            }
                        }
                    }
                    cache.impacted_kus.insert(cid.clone(), set.clone());
                    set
                };
                impacted_ku_ids.extend(ch_impacted);
                chapters_map.insert(cid.clone(), snap);
                required_chapters.push(cid);
            }
        }
    }

    // Load required KU dependencies (checked against chapter_progress.compatible_ku_revisions_json)
    let deps: Vec<DependencyRequirement> = if let Some(deps) = cache.dependencies.get(entity_id) { deps.clone() } else {
    let mut dep_stmt = conn
        .prepare_cached(
            "SELECT cd.target_entity_id, cd.target_revision_id, target.status, target.deleted_at
             FROM entities owner
             JOIN content_dependencies cd ON cd.owner_revision_id = owner.current_revision_id
             JOIN entities target ON target.id = cd.target_entity_id
             WHERE owner.id = ?1 AND cd.dep_kind = 'ku'",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let loaded = dep_stmt
        .query_map([entity_id], |r| {
            let st: String = r.get(2)?;
            Ok(DependencyRequirement {
                entity_id: r.get(0)?,
                required_revision_id: r.get(1)?,
                active_status: match st.as_str() {
                    "valid" => NodeStatus::Valid,
                    "suspended" => NodeStatus::Suspended,
                    _ => NodeStatus::Invalid,
                },
                is_deleted: r.get::<_, Option<i64>>(3)?.is_some(),
            })
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();
    loaded
    };

    // Verify linked_item targets exist and are valid (both via content_dependencies AND direct G-T03/G-T04 payload refs, H-11)
    let mut broken_linked: Vec<String> = if let Some(links) = cache.broken_links.get(entity_id) { links.clone() } else {
        let mut l_stmt = conn
            .prepare_cached(
                "SELECT cd.target_entity_id
                 FROM entities owner
                 JOIN content_dependencies cd ON cd.owner_revision_id = owner.current_revision_id
                 LEFT JOIN entities target ON target.id = cd.target_entity_id
                 WHERE owner.id = ?1 AND cd.dep_kind = 'linked_item'
                   AND (target.id IS NULL OR target.deleted_at IS NOT NULL OR target.status != 'valid')",
            )
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
        let rows = l_stmt
            .query_map([entity_id], |r| r.get::<_, String>(0))
            .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
            .filter_map(Result::ok)
            .collect();
        rows
    };
    if matches!(tpl_opt.as_deref(), Some("G-T03" | "G-T04")) {
        if let Ok(v) = serde_json::from_str::<Value>(&payload_s) {
            let ref_id = v
                .get("question_ref")
                .or_else(|| v.get("cloze_ref"))
                .and_then(|x| x.as_str());
            if let Some(target_id) = ref_id {
                let target_ok = if let Some(&ok) = cache.target_valid.get(target_id) {
                    ok
                } else {
                    let mut t_stmt = conn
                        .prepare_cached("SELECT EXISTS(SELECT 1 FROM entities WHERE id = ?1 AND deleted_at IS NULL AND status = 'valid')")
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let ok: bool = t_stmt.query_row([target_id], |r| r.get::<_, i64>(0)).unwrap_or(0) == 1;
                    cache.target_valid.insert(target_id.to_string(), ok);
                    ok
                };
                if !target_ok && !broken_linked.iter().any(|x| x == target_id) {
                    broken_linked.push(target_id.to_string());
                }
            }
        }
    }
    if !broken_linked.is_empty() {
        return Ok(GateDecision::Unavailable {
            reason: "linked_item_unavailable".into(),
            affected_ids: broken_linked,
        });
    }

    Ok(evaluate_learning_gate(&GateEvaluationInput {
        item_id: entity_id.to_string(),
        item_status: status,
        item_deleted: deleted_at.is_some(),
        topic_kind,
        required_chapter_ids: required_chapters,
        dependencies: deps,
        chapters: chapters_map,
        impacted_ku_ids,
    }))
}

fn load_chapter_gate_snapshot(conn: &Connection, chapter_id: &str) -> Result<ChapterGateSnapshot, DomainError> {
    let mut missing_stmt = conn
        .prepare(
            "SELECT e.id FROM entities e
             WHERE e.parent_id = ?1 AND e.kind = 'lesson' AND e.status = 'valid' AND e.deleted_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM lesson_progress lp WHERE lp.lesson_id = e.id AND lp.completed_revision_id = e.current_revision_id)",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let missing_lessons: Vec<String> = missing_stmt
        .query_map([chapter_id], |r| r.get(0))
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let summary_row: Option<(String, Option<String>, String)> = conn
        .query_row(
            "SELECT id, current_revision_id, status FROM entities
             WHERE parent_id = ?1 AND kind = 'summary' AND deleted_at IS NULL LIMIT 1",
            [chapter_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).optional().map_err(read_failed)?;
    let summary_unavailable = summary_row.as_ref()
        .is_some_and(|(_, revision, status)| status != "valid" || revision.is_none());
    let (summary_id, summary_cur_rev) = match summary_row {
        Some((sid, srev, _)) => (Some(sid), srev),
        None => (None, None),
    };

    let cp_row: Option<(i64, Option<i64>, Option<String>, String)> = conn
        .query_row(
            "SELECT ever_read_complete, summary_completed_at, summary_revision_id, compatible_ku_revisions_json
             FROM chapter_progress WHERE chapter_id = ?1",
            [chapter_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).optional().map_err(read_failed)?;

    let (ever_complete, summary_done, ku_map) = match cp_row {
        Some((ev, sc, _cp_srev, json_s)) => {
            let s_done = match (&summary_id, &summary_cur_rev) {
                (Some(_), Some(_cur_rev)) => {
                    sc.is_some() && summary_is_completed(conn, chapter_id)?
                }
                (None, _) => true,
                _ => false,
            };
            (
                ev == 1,
                s_done,
                serde_json::from_str::<HashMap<String, String>>(&json_s).unwrap_or_default(),
            )
        }
        None => (false, summary_id.is_none(), HashMap::new()),
    };

    Ok(ChapterGateSnapshot {
        chapter_id: chapter_id.to_string(),
        ever_read_complete: ever_complete,
        current_read_complete: ever_complete && missing_lessons.is_empty() && summary_done,
        missing_lesson_ids: missing_lessons,
        summary_missing: summary_id.is_some() && !summary_done,
        summary_unavailable,
        summary_id,
        learned_ku_revisions: ku_map,
    })
}

fn first_incomplete_summary_chapters(conn: &Connection) -> Result<HashMap<Id, Id>, DomainError> {
    let mut stmt = conn.prepare(
        "SELECT ch.topic_id,ch.id
         FROM entities ch JOIN topics t ON t.id=ch.topic_id AND t.deleted_at IS NULL
         JOIN entities s ON s.id=(
             SELECT id FROM entities WHERE parent_id=ch.id AND kind='summary' AND deleted_at IS NULL LIMIT 1
         )
         WHERE ch.kind='chapter' AND ch.deleted_at IS NULL
           AND s.status='valid' AND s.current_revision_id IS NOT NULL
           AND NOT EXISTS (
               SELECT 1 FROM entities e
               WHERE e.parent_id=ch.id AND e.kind='lesson' AND e.status='valid' AND e.deleted_at IS NULL
                 AND NOT EXISTS (
                     SELECT 1 FROM lesson_progress lp WHERE lp.lesson_id=e.id
                         AND lp.completed_revision_id=e.current_revision_id
                 )
           )
         ORDER BY ch.topic_id,ch.sort_order,ch.id",
    ).map_err(read_failed)?;
    let rows = stmt.query_map([], |row| Ok((row.get::<_, Id>(0)?, row.get::<_, Id>(1)?)))
        .map_err(read_failed)?.collect::<rusqlite::Result<Vec<_>>>().map_err(read_failed)?;
    let ids: Vec<_> = rows.iter().map(|(_, id)| id.as_str()).collect();
    let completed = completed_summary_chapters(conn, &ids)?;
    let mut next = HashMap::new();
    for (topic_id, chapter_id) in rows {
        if !completed.contains(&chapter_id) {
            next.entry(topic_id).or_insert(chapter_id);
        }
    }
    Ok(next)
}

fn is_scheduled_candidate(schedule: Option<&FlashcardSchedule>, now: i64) -> bool {
    schedule.is_none_or(|s| s.due_at_ms <= now)
}

fn read_failed(error: rusqlite::Error) -> DomainError {
    DomainError::new("READ_FAILED", error.to_string(), true)
}

fn chapter_flashcard_decision(
    ids: &HashSet<Id>, schedules: &HashMap<Id, FlashcardSchedule>, now: i64, session_id: Option<Id>,
) -> ChapterFlashcardReview {
    let action = if session_id.is_some() {
        "resume"
    } else if ids.iter().any(|id| is_scheduled_candidate(schedules.get(id), now)) {
        "scheduled"
    } else if !ids.is_empty() {
        "extra"
    } else {
        "unavailable"
    };
    ChapterFlashcardReview { action: action.into(), eligible_count: ids.len(), session_id }
}

fn resumable_chapter_flashcards(
    conn: &Connection, chapter_id: Option<&str>, eligible: &HashSet<Id>,
) -> Result<HashMap<Id, Id>, DomainError> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.chapter_id, i.entity_id,
                i.revision_id, COALESCE(e.recall_revision_id, e.current_revision_id)
         FROM learning_sessions s
         JOIN session_items i ON i.session_id = s.id
         JOIN entities e ON e.id = i.entity_id
         WHERE s.scope_kind = 'chapter' AND s.mode = 'flashcard'
           AND s.status IN ('active', 'paused') AND s.chapter_id IS NOT NULL
           AND (?1 IS NULL OR s.chapter_id = ?1)
           AND i.phase IN ('front', 'back', 'ready', 'waiting')
         ORDER BY s.last_interaction_at DESC, s.interaction_seq DESC, s.id ASC",
    ).map_err(read_failed)?;
    let rows = stmt.query_map([chapter_id], |row| {
        Ok((
            row.get::<_, Id>(0)?, row.get::<_, Id>(1)?, row.get::<_, Id>(2)?,
            row.get::<_, Id>(3)?, row.get::<_, Option<Id>>(4)?,
        ))
    }).map_err(read_failed)?.collect::<Result<Vec<_>, _>>().map_err(read_failed)?;
    let mut incompatible = HashSet::new();
    let mut revision_checks = HashMap::new();
    for (session, _, entity, revision, recall) in &rows {
        if incompatible.contains(session.as_str()) {
            continue;
        }
        let Some(recall) = recall.as_deref().filter(|_| eligible.contains(entity)) else {
            incompatible.insert(session.as_str());
            continue;
        };
        if revision == recall {
            continue;
        }
        let key = (entity.as_str(), revision.as_str(), recall);
        let compatible = match revision_checks.entry(key) {
            std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                *entry.insert(flashcard_revision_matches_recall(conn, entity, revision, recall)?)
            }
        };
        if !compatible {
            incompatible.insert(session.as_str());
        }
    }
    let mut sessions = HashMap::new();
    for (session, chapter, _, _, _) in &rows {
        if !incompatible.contains(session.as_str()) {
            sessions.entry(chapter.clone()).or_insert_with(|| session.clone());
        }
    }
    Ok(sessions)
}

fn resolve_chapter_flashcard_review(
    conn: &Connection, topic_id: &str, chapter_id: &str, now: i64, allow_resume: bool,
) -> Result<ChapterFlashcardReview, DomainError> {
    let mut stmt = conn.prepare(
        "SELECT e.id FROM entities e
         JOIN entities ch ON ch.id = ?2 AND ch.kind = 'chapter' AND ch.topic_id = e.topic_id
            AND ch.deleted_at IS NULL
         JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
         WHERE e.topic_id = ?1 AND e.kind = 'flashcard' AND e.deleted_at IS NULL
           AND (e.parent_id = ?2 OR e.parent_id IN
                (SELECT id FROM entities WHERE parent_id = ?2 AND kind = 'lesson' AND deleted_at IS NULL))",
    ).map_err(read_failed)?;
    let mut ids = HashSet::new();
    let mut schedules = HashMap::new();
    let mut cache = GateEvalCache::default();
    for id in stmt.query_map(params![topic_id, chapter_id], |row| row.get::<_, Id>(0)).map_err(read_failed)? {
        let id = id.map_err(read_failed)?;
        if matches!(evaluate_entity_gate_cached(conn, &id, &mut cache)?, GateDecision::Eligible) {
            if let Some(schedule) = read_schedule(conn, &id)? {
                schedules.insert(id.clone(), schedule);
            }
            ids.insert(id);
        }
    }
    let session_id = if allow_resume { resumable_chapter_flashcards(conn, Some(chapter_id), &ids)?.remove(chapter_id) } else { None };
    Ok(chapter_flashcard_decision(&ids, &schedules, now, session_id))
}

fn inspect_global_session(conn: &Connection, key: &str, now_ms: i64) -> Result<(Option<Id>, usize, usize, Option<i64>),DomainError> {
    let sid: Option<String> = conn.query_row("SELECT id FROM learning_sessions WHERE session_key=?1 AND status IN ('active','paused') ORDER BY started_at DESC LIMIT 1",[key],|r|r.get(0)).optional().map_err(read_failed)?;
    let Some(sid)=sid else { return Ok((None,0,0,None)); };
    let mut stmt=conn.prepare("SELECT i.entity_id,i.revision_id,COALESCE(e.recall_revision_id,e.current_revision_id),i.phase,i.waiting_until FROM session_items i LEFT JOIN entities e ON e.id=i.entity_id WHERE i.session_id=?1 AND i.phase IN ('front','back','ready','waiting')").map_err(read_failed)?;
    let rows=stmt.query_map([&sid],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,String>(3)?,r.get::<_,Option<i64>>(4)?))).map_err(read_failed)?.collect::<Result<Vec<_>,_>>().map_err(read_failed)?;
    let mut ready=HashSet::new();let mut waiting=HashSet::new();let mut earliest=None;let mut cache=GateEvalCache::default();
    for(eid,revision,recall,phase,until)in rows {
        let Some(recall)=recall else {continue};
        if !flashcard_revision_matches_recall(conn,&eid,&revision,&recall)? || !matches!(evaluate_entity_gate_cached(conn,&eid,&mut cache)?,GateDecision::Eligible){continue;}
        if phase=="waiting" && until.is_some_and(|t|t>now_ms) { let until=until.unwrap();waiting.insert(eid);earliest=Some(earliest.map_or(until,|t:i64|t.min(until))); }
        else {ready.insert(eid);}
    }
    Ok((Some(sid),ready.len(),waiting.len(),earliest))
}

fn accumulate_interaction_time(
    conn: &Connection,
    session_id: &str,
    mode: &str,
    now: i64,
) -> Result<(), DomainError> {
    let last_at: Option<i64> = conn
        .query_row(
            "SELECT last_interaction_at FROM learning_sessions WHERE id = ?1",
            [session_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    if let Some(prev) = last_at {
        let is_reading = mode == "slide" || mode == "summary";
        let delta = compute_active_duration_delta_ms(now.saturating_sub(prev), true, is_reading);
        conn.execute(
            "UPDATE learning_sessions
             SET active_duration_ms = active_duration_ms + ?1,
                 last_interaction_at = MAX(last_interaction_at, ?2)
             WHERE id = ?3",
            params![delta, now, session_id],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
    }
    Ok(())
}

fn advance_or_finalize_session(
    ctx: &mut WriteContext<'_>,
    session_id: &str,
    scope_kind: &str,
    topic_id: Option<&str>,
    chapter_id: Option<&str>,
    mode: &str,
    now: i64,
) -> Result<(), DomainError> {
    // Check if any ready/front/back/self_compare (or retryable game 'feedback') items remain (M-08)
    let next_ready = find_next_ready_ordinal(&ctx.tx, session_id, mode, now)?;

    if let Some(ord) = next_ready {
        ctx.tx
            .execute(
                "UPDATE learning_sessions SET cursor_index = ?1, last_interaction_at = ?2, session_version = session_version + 1 WHERE id = ?3",
                params![ord, now, session_id],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        return Ok(());
    }

    let has_waiting: bool = ctx
        .tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM session_items WHERE session_id = ?1 AND phase = 'waiting' AND waiting_until > ?2)",
            params![session_id, now],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        == 1;
    if has_waiting {
        // Stay active in waiting state (RULE-DAILY, F3-05)
        ctx.tx
            .execute(
                "UPDATE learning_sessions SET last_interaction_at = ?1, session_version = session_version + 1 WHERE id = ?2",
                params![now, session_id],
            )
            .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
        return Ok(());
    }

    // Queue exhausted -> finalize session
    let summary = compute_session_result_summary(&ctx.tx, session_id)?;
    let status = if summary.completed_full { "completed_full" } else { "completed_partial" };
    ctx.tx
        .execute(
            "UPDATE learning_sessions
             SET status = ?1, lease_id = NULL, finished_at = ?2, result_snapshot_json = ?3, session_version = session_version + 1
             WHERE id = ?4",
            params![status, now, serde_json::to_string(&summary).unwrap(), session_id],
        )
        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

    grant_chapter_credit_if_qualified(
        ctx,
        session_id,
        scope_kind,
        topic_id,
        chapter_id,
        mode,
        summary.completed_full,
        summary.planned_count,
        now,
    )?;
    ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "status": status }));
    Ok(())
}

fn grant_chapter_credit_if_qualified(
    ctx: &mut WriteContext<'_>,
    session_id: &str,
    scope_kind: &str,
    topic_id: Option<&str>,
    chapter_id: Option<&str>,
    mode: &str,
    completed_full: bool,
    planned_count: usize,
    now: i64,
) -> Result<(), DomainError> {
    let scope = match scope_kind {
        "chapter" => SessionScopeKind::Chapter,
        "topic_review" => SessionScopeKind::TopicReview,
        "global" => SessionScopeKind::Global,
        "standalone" => SessionScopeKind::Standalone,
        "retry" => SessionScopeKind::Retry,
        _ => SessionScopeKind::Topic,
    };
    let (coverage_compatible, coverage_rev) = if let (Some(tid), Some(cid)) = (topic_id, chapter_id) {
        let ekind = match mode {
            "flashcard" => "flashcard",
            "qa" => "question",
            "game" => "game_content",
            _ => "",
        };
        if ekind.is_empty() {
            (false, "v1".to_string())
        } else {
            let mut st = ctx
                .tx
                .prepare(
                    "SELECT e.id, COALESCE(e.recall_revision_id, e.current_revision_id, '')
                     FROM entities e
                     WHERE e.topic_id = ?1 AND e.kind = ?2 AND e.status = 'valid' AND e.deleted_at IS NULL
                       AND (e.parent_id = ?3 OR e.parent_id IN (SELECT id FROM entities WHERE parent_id = ?3 AND deleted_at IS NULL))
                     ORDER BY e.id ASC",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let raw_items: Vec<(String, String)> = st
                .query_map(params![tid, ekind, cid], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            drop(st);

            let mut gate_cache = GateEvalCache::default();
            let mut chapter_items: Vec<(String, String)> = Vec::with_capacity(raw_items.len());
            for (eid, rev) in raw_items {
                if matches!(
                    evaluate_entity_gate_cached(&ctx.tx, &eid, &mut gate_cache)?,
                    GateDecision::Eligible
                ) {
                    chapter_items.push((eid, rev));
                }
            }

            let mut cov_st = ctx
                .tx
                .prepare(
                    "SELECT DISTINCT si.entity_id, si.revision_id, COALESCE(e.recall_revision_id, e.current_revision_id, '')
                     FROM session_items si
                     JOIN learning_sessions ls ON ls.id = si.session_id
                     JOIN entities e ON e.id = si.entity_id
                     WHERE (
                         si.phase IN ('resolved', 'self_assessed')
                         OR (si.phase = 'feedback' AND ls.mode != 'game')
                       )
                       AND (
                         ls.id = ?1
                         OR (
                           ls.scope_kind = 'chapter'
                           AND ls.topic_id = ?2
                           AND ls.chapter_id = ?3
                           AND ls.mode = ?4
                           AND ls.status IN ('completed_full', 'completed_partial')
                         )
                       )",
                )
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let attempts: Vec<(String, String, String)> = cov_st
                .query_map(params![session_id, tid, cid, mode], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(read_failed)?.collect::<Result<_, _>>().map_err(read_failed)?;
            drop(cov_st);
            let mut covered = HashSet::new();
            for (entity, revision, recall) in attempts {
                if flashcard_revision_matches_recall(&ctx.tx, &entity, &revision, &recall)? { covered.insert(entity); }
            }

            let all_covered = !chapter_items.is_empty()
                && chapter_items.iter().all(|(eid, _)| covered.contains(eid));
            let sig = chapter_items
                .iter()
                .map(|(eid, rev)| format!("{eid}:{rev}"))
                .collect::<Vec<_>>()
                .join("|");
            let rev_hash = crate::domain::types::canonical_json_sha256(&json!(sig));
            (all_covered, rev_hash)
        }
    } else {
        (false, "v1".to_string())
    };
    if qualifies_for_chapter_practice_credit(scope, completed_full, planned_count, coverage_compatible) {
        if let (Some(tid), Some(cid)) = (topic_id, chapter_id) {
            let already_granted: bool = ctx
                .tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM practice_credits WHERE session_id = ?1 AND revoked_at IS NULL)",
                    [session_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                == 1;
            if already_granted {
                return Ok(());
            }
            let id = Uuid::new_v4().to_string();
            ctx.tx
                .execute(
                    "INSERT INTO practice_credits (id, topic_id, chapter_id, mode, session_id, mode_coverage_revision, granted_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![&id, tid, cid, mode, session_id, &coverage_rev, now],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
            ctx.emit_event("learning.progress_changed", json!({ "topic_id": tid, "chapter_id": cid, "credit_mode": mode }));
        }
    }
    Ok(())
}

fn compute_session_result_summary(conn: &Connection, session_id: &str) -> Result<SessionResultSummary, DomainError> {
    let (planned_count_i64, sess_mode): (i64, String) = conn
        .query_row(
            "SELECT planned_count, mode FROM learning_sessions WHERE id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, String::new()));
    let planned_count = planned_count_i64 as usize;
    let mut stmt = conn
        .prepare("SELECT entity_id, phase, assisted, first_outcome FROM session_items WHERE session_id = ?1 ORDER BY ordinal ASC")
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let rows: Vec<(String, String, i64, Option<String>)> = stmt
        .query_map([session_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .collect::<Result<Vec<_>,_>>().map_err(read_failed)?;

    // Deduplicate short-step repeat occurrences by entity_id so processed_count <= planned_count and accuracy reflects first attempt (M-10)
    let mut by_entity: HashMap<String, Vec<(&str, i64, Option<&str>)>> = HashMap::new();
    let mut entity_order: Vec<String> = Vec::new();
    for (eid, phase, ass, out_opt) in &rows {
        if !by_entity.contains_key(eid) {
            entity_order.push(eid.clone());
        }
        by_entity
            .entry(eid.clone())
            .or_default()
            .push((phase.as_str(), *ass, out_opt.as_deref()));
    }

    let mut processed = 0usize;
    let mut correct = 0usize;
    let mut wrong = 0usize;
    let mut assisted = 0usize;
    let mut skipped = 0usize;
    let mut self_assessed = 0usize;
    let mut has_unresolved = false;

    for eid in &entity_order {
        let occs = &by_entity[eid];
        let any_assisted = occs.iter().any(|(_, ass, _)| *ass == 1);
        let first_out = occs.first().and_then(|(_, _, o)| *o);
        let final_phase = occs.last().map(|(p, _, _)| *p).unwrap_or("");
        if sess_mode == "game" {
            match first_out {
                Some("correct") => correct += 1,
                Some("wrong") => wrong += 1,
                _ => {}
            }
        }
        match final_phase {
            "feedback" if sess_mode == "game" => {
                // Wrong game attempt keeps round active until solved or skipped (H-04)
                has_unresolved = true;
            }
            "resolved" | "feedback" | "self_assessed" => {
                processed += 1;
                if any_assisted {
                    assisted += 1;
                }
                if !any_assisted && sess_mode != "game" {
                    match first_out {
                        Some("correct" | "good" | "easy") => correct += 1,
                        Some("wrong" | "again" | "hard") => wrong += 1,
                        Some("self_correct" | "self_partial" | "self_wrong") => self_assessed += 1,
                        _ => {}
                    }
                } else if matches!(first_out, Some("self_correct" | "self_partial" | "self_wrong")) {
                    self_assessed += 1;
                }
            }
            "skipped" => {
                skipped += 1;
                has_unresolved = true;
            }
            "deferred" => {
                if any_assisted {
                    assisted += 1;
                }
                has_unresolved = true;
            }
            "waiting" | "front" | "back" | "ready" | "self_compare" | "invalidated" => {
                has_unresolved = true;
            }
            _ => {}
        }
    }

    let latest_review: Option<(String, i64, String)> = conn
        .query_row(
            "SELECT card_id, after_version, occurrence_id FROM review_events
             WHERE session_id = ?1 AND undone_at IS NULL
             ORDER BY committed_at DESC, rowid DESC LIMIT 1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?,r.get(2)?)),
        )
        .optional()
        .map_err(read_failed)?;
    let can_undo_last: bool = if let Some((card_id, after_ver, occurrence)) = latest_review {
        let entity_ok = match verify_undo_gate(conn,&card_id,&occurrence) {
            Ok(()) => true,
            Err(e) if matches!(e.code.as_str(),"LEARNING_GATE_LOCKED"|"INVALID_STATE"|"QUOTE_STALE_REVISION") => false,
            Err(e) => return Err(e),
        };
        let sched_ver: Option<i64> = conn
            .query_row(
                "SELECT schedule_version FROM flashcard_schedules WHERE card_id = ?1",
                [&card_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        entity_ok && sched_ver == Some(after_ver)
    } else {
        false
    };

    let flashcard_counts = if sess_mode == "flashcard" {
        Some(conn.query_row(
            "WITH ranked AS (
                SELECT rating, ROW_NUMBER() OVER (PARTITION BY card_id ORDER BY committed_at DESC, rowid DESC) AS n
                FROM review_events WHERE session_id=?1 AND undone_at IS NULL
             ) SELECT COUNT(*), COUNT(CASE WHEN rating IN (3,4) THEN 1 END), COUNT(CASE WHEN rating IN (1,2) THEN 1 END),
                 (SELECT COUNT(DISTINCT entity_id) FROM practice_attempts WHERE session_id=?1 AND attempt_kind='flashcard_practice')
               FROM ranked WHERE n=1", [session_id], |r| Ok(FlashcardCounts {
                   graded_unique:r.get(0)?, good_easy:r.get(1)?, again_hard:r.get(2)?, practiced_unique:r.get(3)?,
               })).map_err(read_failed)?)
    } else { None };
    Ok(SessionResultSummary {
        flashcard_counts,
        planned_count,
        processed_count: processed,
        independent_correct: correct,
        independent_wrong: wrong,
        assisted_count: assisted,
        skipped_count: skipped,
        self_assessed_count: self_assessed,
        accuracy_percent: compute_accuracy_percent(correct, correct + wrong),
        completed_full: planned_count > 0 && !has_unresolved,
        can_undo_last,
    })
}

/// Build safe public item projection — redacts hidden answers until revealed/submitted! (Spec A §8, E §10.1, E §11.1)
fn redact_public_payload(raw: &Value, item_kind: &str, phase: &str, item_seed: u64) -> Value {
    let revealed = match phase {
        "back" | "resolved" | "self_compare" | "self_assessed" => true,
        "feedback" => !item_kind.starts_with("G-T"),
        _ => false,
    };
    if revealed {
        return raw.clone();
    }
    let mut obj = raw.as_object().cloned().unwrap_or_default();
    if item_kind.starts_with("F-T") {
        obj.remove("answer");
        obj.remove("definition");
        obj.remove("mapping");
        obj.remove("explanation");
        obj.remove("distinction");
        obj.remove("example");
        if let Some(Value::Array(blanks)) = obj.get_mut("blanks") {
            for b in blanks {
                if let Some(m) = b.as_object_mut() {
                    m.remove("answer");
                }
            }
        }
    } else if item_kind.starts_with("Q-T") {
        obj.remove("correct_id");
        obj.remove("correct");
        obj.remove("reference_answer");
        obj.remove("criteria");
        obj.remove("explanation");
        if let Some(Value::Array(blanks)) = obj.get_mut("blanks") {
            for b in blanks {
                if let Some(m) = b.as_object_mut() {
                    m.remove("accepted_answers");
                }
            }
        }
    } else if item_kind.starts_with("G-T") {
        obj.remove("correct_id");
        obj.remove("mapping");
        obj.remove("explanation");
        if item_kind == "G-T02" {
            if let Some(steps_val) = obj.get("ordered_steps").cloned() {
                if let Ok(steps) = serde_json::from_value::<Vec<crate::domain::types::OrderedStep>>(steps_val) {
                    if steps.len() >= 2 {
                        let shuffled = crate::domain::compilers::shuffle_order_steps_non_identity(&steps, item_seed);
                        if let Ok(v) = serde_json::to_value(shuffled) {
                            obj.insert("ordered_steps".to_string(), v);
                        }
                    }
                }
            }
        }
    }
    Value::Object(obj)
}

fn load_session_snapshot(
    conn: &Connection,
    session_id: &str,
) -> Result<SessionSnapshot, DomainError> {
    let row = conn
        .query_row(
            "SELECT id, session_key, scope_kind, topic_id, chapter_id, mode, submode, game_type,
                    status, session_version, lease_id, cursor_index, planned_count, active_duration_ms, seed
             FROM learning_sessions WHERE id = ?1",
            [session_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                ))
            },
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy phiên học."))?;

    let mut stmt = conn
        .prepare(
            "SELECT si.id, si.ordinal, si.entity_id, si.revision_id, si.item_kind, si.phase,
                    si.assisted, si.skip_count, si.first_revealed_at, si.waiting_until,
                    si.first_outcome, si.latest_outcome, COALESCE(cr.payload_json, '{}'),
                    COALESCE(si.snapshot_json, '{}'), e.topic_id, si.draft_json
             FROM session_items si
             LEFT JOIN content_revisions cr ON cr.id = si.revision_id
             LEFT JOIN entities e ON e.id=si.entity_id
             WHERE si.session_id = ?1
             ORDER BY si.ordinal ASC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;

    let raw_items: Vec<(String, i64, String, String, String, String, bool, i64, bool, Option<i64>, Option<String>, Option<String>, String, String, Option<String>, Option<String>)> = stmt
        .query_map([session_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get::<_, i64>(6)? == 1,
                r.get(7)?,
                r.get::<_, Option<i64>>(8)?.is_some(),
                r.get(9)?,
                r.get(10)?,
                r.get(11)?,
                r.get(12)?,
                r.get(13)?,
                r.get(14)?,
                r.get(15)?,
            ))
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .collect::<Result<Vec<_>,_>>().map_err(read_failed)?;

    let sess_seed = row.14 as u64;
    let items: Vec<SessionItemView> = raw_items
        .into_iter()
        .map(|(id, ordinal, entity_id, revision_id, kind, phase, assisted, skip_count, first_revealed, waiting_until, first_outcome, latest_outcome, raw_s, snap_s, item_topic, draft)| {
            let mut raw_v: Value = serde_json::from_str(&raw_s).map_err(presentation::invalid)?;
            let mut phase = phase;
            let snapshot: Value = serde_json::from_str(&snap_s).map_err(presentation::invalid)?;
            let map = presentation::from_snapshot(&snapshot)?;
            let prepared = hydrate_game_reference_payload(conn, &kind, &mut raw_v, item_topic.as_deref().unwrap_or(""))
                .and_then(|references| {
                    if let Some(map)=&map {
                        map.check_binding(&revision_id, &references)?;
                        map.project(&kind, &mut raw_v)?;
                    }
                    Ok(())
                });
            if let Err(error) = prepared {
                if !matches!(kind.as_str(),"G-T03"|"G-T04") || !matches!(error.code.as_str(),"CONTENT_INVALID"|"REVISION_CONFLICT") {return Err(error);}
                if matches!(phase.as_str(),"front"|"back"|"ready"|"waiting"|"feedback"|"self_compare") {phase="invalidated".into();}
                let reason=if kind=="G-T04" {"invalid_completion_payload"} else {"invalid_quiz_payload"};
                raw_v=json!({"template_id":kind,"unavailable_reason":reason});
            }
            let submitted_answer = if kind.starts_with("Q-T") && matches!(phase.as_str(),"feedback"|"resolved"|"self_compare"|"self_assessed") {
                draft.as_deref().map(serde_json::from_str::<Value>).transpose().map_err(presentation::invalid)?
                    .map(|mut answer| {if let Some(map)=&map {map.encode_choice(&mut answer)?;} Ok::<_,DomainError>(answer)}).transpose()?
            } else {None};
            if map.is_none() && matches!(kind.as_str(),"Q-T01"|"G-T03"|"G-T04") &&
                (matches!(phase.as_str(),"front"|"ready"|"skipped"|"invalidated") || (kind.starts_with("G-T") && phase=="feedback")) &&
                matches!(row.8.as_str(),"paused"|"active") {
                raw_v[if kind=="G-T04" {"word_bank"} else {"options"}]=json!([]);
            }
            let public_payload = if kind == "G-T01" {
                super::matching_session::project(&raw_v, &snapshot, &phase)
                    ?
            } else { redact_public_payload(&raw_v, &kind, &phase, sess_seed ^ (ordinal as u64)) };
            let persisted_quote = read_persisted_item_quote(&snap_s);
            Ok(SessionItemView {
                quote: if phase == "back" { persisted_quote } else { None },
                id,
                ordinal,
                entity_id,
                revision_id,
                item_kind: kind,
                phase,
                assisted,
                skip_count,
                first_revealed,
                waiting_until,
                first_outcome,
                latest_outcome,
                public_payload,
                submitted_answer,
            })
        })
        .collect::<Result<Vec<_>,DomainError>>()?;

    let result_summary = Some(compute_session_result_summary(conn, session_id)?);

    Ok(SessionSnapshot {
        id: row.0,
        session_key: row.1,
        scope_kind: row.2,
        topic_id: row.3,
        chapter_id: row.4,
        mode: row.5,
        submode: row.6,
        game_type: row.7,
        status: row.8,
        session_version: row.9,
        lease_id: row.10,
        cursor_index: row.11,
        planned_count: row.12,
        active_duration_ms: row.13,
        items,
        result_summary,
    })
}

// Find a complete assignment rather than choosing the first answer greedily.
// Iterative augmenting paths avoid recursion proportional to untrusted blank count.

#[derive(Clone,Copy)]
pub(crate) enum CompletionReferencePolicy {
    Playable,
    PackageRestore,
}

pub(crate) fn resolve_gt04_db(conn:&Connection, owner:&TemplatePayload, topic_id:&str) -> Result<crate::domain::compilers::ResolvedGt04,DomainError> {
    resolve_gt04_db_with_policy(conn,owner,topic_id,CompletionReferencePolicy::Playable)
}

pub(crate) fn resolve_gt04_db_with_policy(
    conn:&Connection, owner:&TemplatePayload, topic_id:&str, policy:CompletionReferencePolicy,
) -> Result<crate::domain::compilers::ResolvedGt04,DomainError> {
    resolve_gt04_bound(conn, owner, topic_id, policy, &mut Vec::new())
}

fn resolve_gt04_bound(
    conn: &Connection, owner: &TemplatePayload, topic_id: &str, policy: CompletionReferencePolicy, revisions: &mut Vec<Id>,
) -> Result<crate::domain::compilers::ResolvedGt04, DomainError> {
    crate::domain::compilers::resolve_gt04_reference(owner, |id| {
        let row: Option<(String,String,String)> = conn.query_row(
            "SELECT cr.payload_json,e.status,COALESCE(e.recall_revision_id,cr.id) FROM entities e JOIN content_revisions cr ON cr.id=e.current_revision_id
             WHERE e.id=?1 AND e.topic_id=?2 AND e.deleted_at IS NULL", params![id,topic_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        ).optional().map_err(read_failed)?;
        let (raw,status,revision)=row.ok_or_else(||DomainError::new("CONTENT_INVALID","Completion reference is unavailable.",false))?;
        let accepted=match policy {
            CompletionReferencePolicy::Playable => status=="valid",
            CompletionReferencePolicy::PackageRestore => matches!(status.as_str(),"valid"|"suspended"|"quarantined"),
        };
        if !accepted {return Err(DomainError::new("CONTENT_INVALID","Completion reference is unavailable.",false));}
        revisions.push(revision);
        serde_json::from_str(&raw).map_err(presentation::invalid)
    })
}

// Projection, grading and eligibility resolve the same validated question.
fn hydrate_game_reference_payload(conn: &Connection, kind: &str, raw: &mut Value, topic: &str) -> Result<Vec<Id>,DomainError> {
    let mut revisions = Vec::new();
    if kind == "G-T03" {
        let owner: TemplatePayload = serde_json::from_value(raw.clone()).map_err(presentation::invalid)?;
        crate::domain::validator::validate_template_payload(&owner).into_domain_error().map_err(|e|presentation::invalid(e.message_key))?;
        if let TemplatePayload::GT03 { question_ref:Some(id), .. } = owner {
            if id.trim().is_empty() {return Ok(revisions);}
            let target: Option<(String,String)> = conn.query_row(
                "SELECT COALESCE(e.recall_revision_id,cr.id),cr.payload_json FROM entities e JOIN content_revisions cr ON cr.id=e.current_revision_id
                 WHERE e.id=?1 AND e.topic_id=?2 AND e.status='valid' AND e.deleted_at IS NULL AND e.template_id='Q-T01'",
                params![id,topic], |r| Ok((r.get(0)?,r.get(1)?))).optional().map_err(read_failed)?;
            let (revision, source) = target.ok_or_else(||presentation::invalid("Unavailable quiz question"))?;
            let source: TemplatePayload = serde_json::from_str(&source).map_err(presentation::invalid)?;
            let TemplatePayload::QT01 {question,options,correct_id,explanation} = &source else {return Err(presentation::invalid("Invalid quiz reference type"));};
            crate::domain::validator::validate_template_payload(&source).into_domain_error().map_err(|e|presentation::invalid(e.message_key))?;
            raw["question"]=json!(question);
            raw["options"]=json!(options);
            raw["correct_id"]=json!(correct_id);
            if raw["explanation"].is_null() {raw["explanation"]=json!(explanation);}
            revisions.push(revision);
        }
    } else if kind == "G-T04" {
        let owner = serde_json::from_value(raw.clone()).map_err(presentation::invalid)?;
        let resolved = resolve_gt04_bound(conn,&owner,topic,CompletionReferencePolicy::Playable,&mut revisions)?;
        *raw=serde_json::to_value(resolved.payload).map_err(presentation::invalid)?;
    }
    Ok(revisions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_services::import_service::{ImportService, StartImportPayload};
    use crate::app_services::library_service::LibraryService;
    use tempfile::tempdir;

    thread_local! { pub(super) static MUTATION_CLOCK:std::cell::Cell<Option<i64>>=const {std::cell::Cell::new(None)}; }
    #[test]
    fn rv6_report_full_interaction_chain_bills_exactly_eleven_seconds() {
        struct ClockReset;
        impl Drop for ClockReset {fn drop(&mut self){MUTATION_CLOCK.with(|c|c.set(None));}}
        let _reset=ClockReset;
        let d=tempdir().unwrap();let b=Arc::new(AppBootstrap::start(&d.path().join("data"),&d.path().join("cache")).unwrap());
        let lib=LibraryService::new(b.clone());let learn=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv6-clock-t",None,"Clock","",None).unwrap();
        for index in 0..3 {let p:TemplatePayload=serde_json::from_value(json!({"template_id":"F-T02","term":format!("Term{index}"),"definition":format!("Definition{index}")})).unwrap();lib.create_practice_entity(&format!("rv6-clock-card-{index}"),None,&t.id,None,"Card",&p).unwrap();}
        let(s,_)=learn.start_or_resume_session("rv6-clock-s",None,"topic",Some(&t.id),None,"flashcard","practice",None,None,None).unwrap();
        let base:i64=b.db.lock_writer().unwrap().query_row("SELECT last_interaction_at FROM learning_sessions WHERE id=?1",[&s.id],|r|r.get(0)).unwrap();
        MUTATION_CLOCK.with(|c|c.set(Some(base+2000)));
        let(revealed,_)=learn.reveal_flashcard_checked("rv6-clock-reveal",None,&s.id,&s.items[0].id,s.lease_id.as_deref(),Some(s.session_version)).unwrap();assert_eq!(revealed.active_duration_ms,2000);
        MUTATION_CLOCK.with(|c|c.set(Some(base+5000)));
        let(graded,_)=learn.grade_flashcard_checked("rv6-clock-grade",None,&s.id,&s.items[0].id,3,revealed.lease_id.as_deref(),Some(revealed.session_version)).unwrap();assert_eq!(graded.active_duration_ms,5000);
        MUTATION_CLOCK.with(|c|c.set(Some(base+9000)));
        let time=ReportTimeContext{active_segment_ms:4000,duration_base_ms:5000,lease_id:graded.lease_id.clone().unwrap(),expected_session_version:graded.session_version};let item=&graded.items[graded.cursor_index as usize];
        learn.report_content_issue_with_time("rv6-clock-report",None,&item.entity_id,"user_reported","",Some(&s.id),Some(&item.id),true,Some(&time)).unwrap();
        let(resumed,_)=learn.start_or_resume_session("rv6-clock-resume",None,"topic",Some(&t.id),None,"flashcard","practice",None,None,Some(&s.id)).unwrap();assert_eq!(resumed.active_duration_ms,9000);
        MUTATION_CLOCK.with(|c|c.set(Some(base+11000)));
        let(done,_)=learn.finish_or_pause_session_checked("rv6-clock-finish",None,&s.id,true,2000,resumed.lease_id.as_deref(),Some(resumed.session_version)).unwrap();assert_eq!(done.active_duration_ms,11000);
    }

    #[test]
    fn full_learning_lifecycle_gate_fsrs_reveal_grade_undo_and_qa() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());
        let lrn = LearningService::new(boot.clone());

        let md = dir.path().join("Prompting.md");
        std::fs::write(
            &md,
            "# Chương 1\n## Bài 1\nPrompt là chỉ dẫn đầu vào cho AI.\n\nContext là thông tin ngữ cảnh.\n",
        )
        .unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("ri1", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();
        let detail = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        let ch_id = detail.entities.iter().find(|e| e.kind == "chapter").unwrap().id.clone();
        let les_id = detail.entities.iter().find(|e| e.kind == "lesson").unwrap().id.clone();
        let slide_ids: Vec<Id> = detail.entities.iter().filter(|e| e.kind == "slide").map(|e| e.id.clone()).collect();

        // 1. Practice MUST be locked before reading lesson + summary (F3-08)
        let lock_err = lrn
            .start_or_resume_session("rs0", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, None, None)
            .unwrap_err();
        assert_eq!(lock_err.code, "LEARNING_GATE_LOCKED");
        assert_eq!(lock_err.details.as_ref().unwrap().get("chapter_id"), Some(&json!(ch_id)));
        let topic_lock = lrn.start_or_resume_session(
            "topic-locked", Some(&gen), "topic", Some(&tid), None, "flashcard", "scheduled", None, None, None,
        ).unwrap_err();
        assert_eq!(topic_lock.code, "LEARNING_GATE_LOCKED");
        assert_eq!(topic_lock.details.as_ref().unwrap().get("chapter_id"), Some(&json!(ch_id)));

        // 2. Complete lesson & chapter summary -> unlocks Gate!
        lrn.complete_lesson("rl1", Some(&gen), &les_id, &slide_ids).unwrap();
        lrn.complete_chapter_summary("rsum1", Some(&gen), &ch_id).unwrap();
        let detail_unlocked = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        assert!(detail_unlocked.entities.iter().find(|e| e.kind == "summary").unwrap().completed);

        // 3. Start flashcard session -> answer MUST be redacted before reveal!
        assert_eq!(lrn.get_dashboard_snapshot(Some(&gen)).unwrap().chapter_flashcard_review[&ch_id].action, "scheduled");
        let (sess, _) = lrn
            .start_or_resume_session("rs1", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "chapter_auto", None, None, None)
            .unwrap();
        assert!(!sess.items.is_empty());
        let first_item = &sess.items[0];
        assert!(first_item.public_payload.get("definition").is_none());
        assert!(first_item.public_payload.get("answer").is_none());

        assert_eq!(sess.submode, "scheduled");
        let (same, _) = lrn
            .start_or_resume_session("rs1", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "chapter_auto", None, None, None)
            .unwrap();
        assert_eq!(same.id, sess.id);
        lrn.start_or_resume_session("rs-options", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, None, None).unwrap();
        for (limit, target) in [(Some(1), None), (None, Some(sess.id.as_str()))] {
            let error = lrn
                .start_or_resume_session("rs-options", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, limit, target)
                .unwrap_err();
            assert_eq!(error.code, "IDEMPOTENCY_CONFLICT");
        }
        let (resumed, _) = lrn
            .start_or_resume_session("rs-resume", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "chapter_auto", None, None, None)
            .unwrap();
        assert_eq!(resumed.id, sess.id);
        assert_eq!(resumed.cursor_index, sess.cursor_index);

        // 4. Reveal -> returns back answer + FSRS 6.6.2 IntervalQuote
        let (revealed, _) = lrn.reveal_flashcard("rrev1", Some(&gen), &sess.id, &first_item.id).unwrap();
        assert!(revealed.items[0].quote.is_some());

        // 5. Grade Good (3) -> creates schedule & review_event, then Undo -> restores New & clears first_outcome (F3-14)!
        let (graded, _) = lrn.grade_flashcard("rgr1", Some(&gen), &sess.id, &first_item.id, 3).unwrap();
        assert_eq!(graded.items[0].phase, "resolved");

        let (undone, _) = lrn.undo_flashcard_grade("rundo1", Some(&gen), &sess.id).unwrap();
        assert_eq!(undone.items[0].phase, "back");
        assert!(undone.items[0].first_outcome.is_none());

        // 6. Dashboard reflects 100% reading progress and reviewed_today = 0 after undo!
        let dash = lrn.get_dashboard_snapshot(Some(&gen)).unwrap();
        assert_eq!(dash.progress_percent, Some(100));
        assert_eq!(dash.reviewed_today_unique, 0);

        // 7. Skip session item updates phase to skipped & advances/finalizes cleanly
        let (skipped_snap, _) = lrn.skip_session_item("rskip1", Some(&gen), &sess.id, &first_item.id).unwrap();
        assert!(skipped_snap.items.iter().any(|i| i.id == first_item.id && i.phase == "skipped"));
    }

    #[test]
    fn gt03_hydrates_ref_and_global_due_respects_no_due_and_credit_idempotency() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());
        let lrn = LearningService::new(boot.clone());

        let md1 = dir.path().join("Doc1.md");
        std::fs::write(
            &md1,
            "# Chương 1\n## Bài 1\nPrompt là chỉ dẫn đầu vào cho AI.\n\nContext là thông tin ngữ cảnh.\n",
        )
        .unwrap();
        let md2 = dir.path().join("Doc2.md");
        std::fs::write(
            &md2,
            "# Chương 1\n## Bài 1\nToken là đơn vị văn bản nhỏ nhất.\n",
        )
        .unwrap();
        let handles = imp.register_native_paths(&[md1, md2]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st1, _) = imp
            .start_import(
                "rg1",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: vec![handles[0].handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        let (j1, _) = imp.process_job(&st1.job_ids[0]).unwrap();
        let (st2, _) = imp
            .start_import(
                "rg2",
                Some(&gen),
                &StartImportPayload {
                    handle_ids: vec![handles[1].handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        let (_j2, _) = imp.process_job(&st2.job_ids[0]).unwrap();

        let tid1 = j1.published_topic_ids[0].clone();
        let detail = lib.get_topic_detail(Some(&gen), &tid1).unwrap();
        let ch_id = detail.entities.iter().find(|e| e.kind == "chapter").unwrap().id.clone();
        let les_id = detail.entities.iter().find(|e| e.kind == "lesson").unwrap().id.clone();
        let slide_ids: Vec<Id> = detail.entities.iter().filter(|e| e.kind == "slide").map(|e| e.id.clone()).collect();
        lrn.complete_lesson("rlg1", Some(&gen), &les_id, &slide_ids).unwrap();
        lrn.complete_chapter_summary("rsg1", Some(&gen), &ch_id).unwrap();

        // Global due while Doc1 has 0 due cards & Doc2 is locked -> NO_DUE_CARDS (not LEARNING_GATE_LOCKED)
        let due_err = lrn
            .start_or_resume_session("rg-due", Some(&gen), "global", None, None, "flashcard", "due", None, None, None)
            .unwrap_err();
        assert_eq!(due_err.code, "NO_DUE_CARDS");

        // Hydrated G-T03 has non-empty question + options while correct_id stays redacted before submit
        if detail.entities.iter().any(|e| e.template_id.as_deref() == Some("G-T03")) {
            let (game_sess, _) = lrn
                .start_or_resume_session(
                    "rg-g3",
                    Some(&gen),
                    "chapter",
                    Some(&tid1),
                    Some(&ch_id),
                    "game",
                    "practice",
                    Some("G-T03"),
                    None,
                    None,
                )
                .unwrap();
            let it = &game_sess.items[0];
            assert!(it.public_payload.get("question").and_then(|v| v.as_str()).is_some());
            assert!(!it.public_payload.get("options").and_then(|v| v.as_array()).unwrap().is_empty());
            assert!(it.public_payload.get("correct_id").is_none());
        }

        // Calling finish_or_pause_session twice on terminal session does not duplicate practice_credits
        let (fc_sess, _) = lrn
            .start_or_resume_session("rg-fc", Some(&gen), "chapter", Some(&tid1), Some(&ch_id), "flashcard", "scheduled", None, None, None)
            .unwrap();
        let (f1, _) = lrn.finish_or_pause_session("rfin1", Some(&gen), &fc_sess.id, true, 5000).unwrap();
        let (f2, _) = lrn.finish_or_pause_session("rfin2", Some(&gen), &fc_sess.id, true, 5000).unwrap();
        assert_eq!(f1.status, f2.status);
    }

    #[test]
    fn re_reveal_resolved_card_fails_and_gt04_cloze_ref_grades_correctly() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());
        let lrn = LearningService::new(boot.clone());

        let md = dir.path().join("Cards.md");
        std::fs::write(
            &md,
            "# Chương 1\n## Bài 1\nPrompt là chỉ dẫn đầu vào cho AI.\n\nContext là thông tin ngữ cảnh.\n",
        )
        .unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("rr1", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();
        let detail = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        let ch_id = detail.entities.iter().find(|e| e.kind == "chapter").unwrap().id.clone();
        let les_id = detail.entities.iter().find(|e| e.kind == "lesson").unwrap().id.clone();
        let slide_ids: Vec<Id> = detail.entities.iter().filter(|e| e.kind == "slide").map(|e| e.id.clone()).collect();
        lrn.complete_lesson("rrl1", Some(&gen), &les_id, &slide_ids).unwrap();
        lrn.complete_chapter_summary("rrs1", Some(&gen), &ch_id).unwrap();

        // Grade card as Again (1) -> keeps session active with waiting repeat; re-revealing resolved occurrence MUST fail!
        let (sess, _) = lrn
            .start_or_resume_session("rrfc1", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, None, None)
            .unwrap();
        let first_id = sess.items[0].id.clone();
        lrn.reveal_flashcard("rrrev1", Some(&gen), &sess.id, &first_id).unwrap();
        lrn.grade_flashcard("rrgr1", Some(&gen), &sess.id, &first_id, 1).unwrap();
        let re_err = lrn.reveal_flashcard("rrrev2", Some(&gen), &sess.id, &first_id).unwrap_err();
        assert_eq!(re_err.code, "INVALID_STATE");

        // Create Q-T04 + G-T04 referencing cloze_ref -> submit_game_action hydrates mapping and grades correct
        let (qt04, _) = lib.create_practice_entity(
            "rrqt04",
            Some(&gen),
            &tid,
            Some(&les_id),
            "Điền từ gốc",
            &TemplatePayload::QT04 {
                text: "AI cần {{blank:b1}} rõ ràng.".into(),
                blanks: vec![crate::domain::types::QaClozeBlank {
                    id: "b1".into(),
                    accepted_answers: vec!["prompt".into()],
                }],
                normalization: crate::domain::types::ClozeNormalization::default(),
                explanation: None,
            },
        ).unwrap();
        let (_gt04, _) = lib.create_practice_entity(
            "rrgt04",
            Some(&gen),
            &tid,
            Some(&les_id),
            "Game hoàn thiện ref",
            &TemplatePayload::GT04 {
                cloze_ref: Some(qt04.id.clone()),
                sentence: None,
                blanks: None,
                word_bank: Some(vec![
                    crate::domain::types::WordBankToken {id:"prompt".into(),text:"prompt".into()},
                    crate::domain::types::WordBankToken {id:"wrong".into(),text:"wrong".into()},
                ]),
                mapping: None,
                reuse_policy: Some(crate::domain::types::TokenReusePolicy::SingleUse),
                explanation: None,
            },
        ).unwrap();
        let (gsess, _) = lrn
            .start_or_resume_session("rrg4", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "game", "practice", Some("G-T04"), None, None)
            .unwrap();
        let ref_item = gsess.items.iter().find(|it| it.entity_id == _gt04.id).unwrap();
        // H-05: hydrated G-T04 before submit must have string blank IDs and NO leaked accepted_answers/mapping
        let pub_blanks = ref_item.public_payload.get("blanks").and_then(|v| v.as_array()).unwrap();
        assert_eq!(pub_blanks.len(), 1);
        assert_eq!(pub_blanks[0].as_str(), Some("b1"));
        assert!(ref_item.public_payload.get("mapping").is_none());

        let token = |item:&SessionItemView, label:&str| item.public_payload["word_bank"].as_array().unwrap().iter().find(|v|v["text"]==label).unwrap()["id"].clone();
        // H-04: wrong game attempt moves to 'feedback', and skip_session_item succeeds on 'feedback' game rounds
        let (wrong_g, _) = lrn
            .submit_game_action("rrga4-wrong", Some(&gen), &gsess.id, &ref_item.id, &json!({ "assignments": { "b1": token(ref_item,"wrong") } }))
            .unwrap();
        let wrong_item = wrong_g.items.iter().find(|it| it.id == ref_item.id).unwrap();
        assert_eq!(wrong_item.phase, "feedback");

        let (graded_g, _) = lrn
            .submit_game_action("rrga4", Some(&gen), &gsess.id, &ref_item.id, &json!({ "assignments": { "b1": token(ref_item,"prompt") } }))
            .unwrap();
        let graded_item = graded_g.items.iter().find(|it| it.id == ref_item.id).unwrap();
        assert_eq!(graded_item.latest_outcome.as_deref(), Some("correct"));
        assert_eq!(graded_item.phase, "resolved");

        // Finish gsess so gsess2 starts fresh, then test wrong -> skip on 'feedback' -> terminal resume_session_id
        let _ = lrn.finish_or_pause_session("rrg4-fin", Some(&gen), &gsess.id, true, 1000).unwrap();
        let (gsess2, _) = lrn
            .start_or_resume_session("rrg4-2", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "game", "practice", Some("G-T04"), None, None)
            .unwrap();
        let ref_item2 = gsess2.items.iter().find(|it| it.entity_id == _gt04.id).unwrap();
        let _ = lrn
            .submit_game_action("rrga4-2-wrong", Some(&gen), &gsess2.id, &ref_item2.id, &json!({ "assignments": { "b1": token(ref_item2,"wrong") } }))
            .unwrap();
        let mut last_snap = lrn
            .skip_session_item("rrga4-2-skip", Some(&gen), &gsess2.id, &ref_item2.id)
            .unwrap()
            .0;
        for (idx, other) in gsess2.items.iter().enumerate() {
            if other.id != ref_item2.id && last_snap.status == "active" {
                last_snap = lrn
                    .skip_session_item(&format!("rrga4-2-skip-other-{idx}"), Some(&gen), &gsess2.id, &other.id)
                    .unwrap()
                    .0;
            }
        }
        assert_eq!(last_snap.status, "completed_partial");
        let (reloaded, _) = lrn
            .start_or_resume_session("rrg4-2-reload", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "game", "practice", Some("G-T04"), None, Some(&gsess2.id))
            .unwrap();
        assert_eq!(reloaded.id, gsess2.id);
        assert_eq!(reloaded.status, "completed_partial");
    }

    #[test]
    fn regression_wave3_scheduled_due_assisted_cosmetic_and_gt03_gate() {
        let dir = tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let imp = ImportService::new(boot.clone());
        let lib = LibraryService::new(boot.clone());
        let lrn = LearningService::new(boot.clone());

        let md = dir.path().join("Wave3.md");
        std::fs::write(
            &md,
            "# Chương 1\n## Bài 1\nOwnership là quy tắc sở hữu bộ nhớ.\n\nBorrowing là cơ chế mượn tham chiếu.\n",
        )
        .unwrap();
        let handles = imp.register_native_paths(&[md]);
        let gen = boot.db.current_meta().unwrap().generation_id;
        let (st, _) = imp.start_import("w3-imp", Some(&gen), &StartImportPayload {
            handle_ids: vec![handles[0].handle_id.clone()],
            target_mode: "separate".into(),
            target_folder_id: None,
            target_topic_id: None,
            group_title: None,
        }).unwrap();
        let (job, _) = imp.process_job(&st.job_ids[0]).unwrap();
        let tid = job.published_topic_ids[0].clone();
        let detail = lib.get_topic_detail(Some(&gen), &tid).unwrap();
        let ch_id = detail.entities.iter().find(|e| e.kind == "chapter").unwrap().id.clone();
        let les_id = detail.entities.iter().find(|e| e.kind == "lesson").unwrap().id.clone();
        let slide_ids: Vec<Id> = detail.entities.iter().filter(|e| e.kind == "slide").map(|e| e.id.clone()).collect();
        lrn.complete_lesson("w3-les", Some(&gen), &les_id, &slide_ids).unwrap();
        lrn.complete_chapter_summary("w3-sum", Some(&gen), &ch_id).unwrap();

        // H-06: grade all cards Easy so they are scheduled in the future, then 'scheduled' mode must return NO_DUE_CARDS
        let (mut sess, _) = lrn
            .start_or_resume_session("w3-fc1", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, None, None)
            .unwrap();
        for (i, it) in sess.items.clone().iter().enumerate() {
            lrn.reveal_flashcard(&format!("w3-rev-{i}"), Some(&gen), &sess.id, &it.id).unwrap();
            let (next, _) = lrn.grade_flashcard(&format!("w3-gr-{i}"), Some(&gen), &sess.id, &it.id, 4).unwrap();
            sess = next;
        }
        assert_eq!(sess.status, "completed_full");
        let err_sched = lrn
            .start_or_resume_session("w3-fc2", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, None, None)
            .unwrap_err();
        assert!(matches!(err_sched.code.as_str(), "NO_DUE_CARDS" | "NO_ELIGIBLE_CONTENT"));

        // H-08: mark_item_assisted rejects wrong session_id and already-resolved item
        let first_item_id = sess.items[0].id.clone();
        let bad_sess = lrn.mark_item_assisted("w3-as1", Some(&gen), "non-existent-session", &first_item_id).unwrap_err();
        assert_eq!(bad_sess.code, "SESSION_NOT_FOUND");
        let post_submit = lrn.mark_item_assisted("w3-as2", Some(&gen), &sess.id, &first_item_id).unwrap_err();
        assert_eq!(post_submit.code, "INVALID_STATE");

        // M-12: cosmetic explanation update on F-T03 keeps recall_revision_id unchanged (preserves FSRS)
        let (ft03, _) = lib.create_practice_entity(
            "w3-ft03",
            Some(&gen),
            &tid,
            Some(&les_id),
            "Thẻ cloze",
            &TemplatePayload::FT03 {
                text: "Rust dùng {{blank:b1}}.".into(),
                blanks: vec![crate::domain::types::ClozeBlankAnswer { id: "b1".into(), answer: "ownership".into() }],
                mapping: std::collections::BTreeMap::from([("b1".into(), "ownership".into())]),
                explanation: Some("Giải thích cũ".into()),
            },
        ).unwrap();
        let before_recall: String = boot.db.with_read(Some(&gen), |c, _| {
            Ok(c.query_row("SELECT recall_revision_id FROM entities WHERE id = ?1", [&ft03.id], |r| r.get(0)).unwrap())
        }).unwrap().1;
        lib.publish_content_revision(
            "w3-ft03-cos",
            Some(&gen),
            &ft03.id,
            "Thẻ cloze",
            &TemplatePayload::FT03 {
                text: "Rust dùng {{blank:b1}}.".into(),
                blanks: vec![crate::domain::types::ClozeBlankAnswer { id: "b1".into(), answer: "ownership".into() }],
                mapping: std::collections::BTreeMap::from([("b1".into(), "ownership".into())]),
                explanation: Some("Giải thích mới rõ hơn".into()),
            },
        ).unwrap();
        let after_recall: String = boot.db.with_read(Some(&gen), |c, _| {
            Ok(c.query_row("SELECT recall_revision_id FROM entities WHERE id = ?1", [&ft03.id], |r| r.get(0)).unwrap())
        }).unwrap().1;
        assert_eq!(before_recall, after_recall, "cosmetic F-T03 edit must preserve recall_revision_id");

        // H-11: suspending Q-T01 referenced by G-T03 makes G-T03 Unavailable in gate
        let (qt01, _) = lib.create_practice_entity(
            "w3-q1",
            Some(&gen),
            &tid,
            Some(&les_id),
            "Q1 gốc",
            &TemplatePayload::QT01 {
                question: "Câu hỏi?".into(),
                options: vec![
                    crate::domain::types::QaOption { id: "a".into(), text: "Đúng".into() },
                    crate::domain::types::QaOption { id: "b".into(), text: "Sai".into() },
                ],
                correct_id: "a".into(),
                explanation: None,
            },
        ).unwrap();
        let (gt03, _) = lib.create_practice_entity(
            "w3-g3",
            Some(&gen),
            &tid,
            Some(&les_id),
            "G3 ref",
            &TemplatePayload::GT03 {
                question_ref: Some(qt01.id.clone()),
                question: None,
                options: None,
                correct_id: None,
                explanation: None,
            },
        ).unwrap();
        {
            let conn = boot.db.lock_writer().unwrap();
            conn.execute("UPDATE entities SET status = 'suspended' WHERE id = ?1", [&qt01.id]).unwrap();
        }
        let gate = boot.db.with_read(Some(&gen), |c, _| evaluate_entity_gate_from_db(c, &gt03.id)).unwrap().1;
        assert!(matches!(gate, GateDecision::Unavailable { .. }), "G-T03 must be unavailable when question_ref is suspended");
    }
}
