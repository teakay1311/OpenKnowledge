use crate::app_services::bootstrap::AppBootstrap;
use crate::app_services::library_service::{load_topic_projection, TopicProjection};
use crate::domain::compilers::{compile_qa_selection, grade_cloze_blank, grade_game_complete, QaCandidate};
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
    DailyReviewInput, RecentAccessRow, ResumeDecision, TopicResumeCandidate,
    UnfinishedSessionCandidate,
};
use crate::domain::settings_policy::local_day_utc_bounds;
use crate::domain::types::{DomainError, EventEnvelope, Id, NodeStatus, TemplatePayload, TopicKind};
use crate::infra::db::WriteContext;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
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
}

pub struct LearningService {
    boot: Arc<AppBootstrap>,
    active_quotes: Mutex<HashMap<Id, IntervalQuote>>,
}

impl LearningService {
    pub fn new(boot: Arc<AppBootstrap>) -> Self {
        Self {
            boot,
            active_quotes: Mutex::new(HashMap::new()),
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
        let now = Utc::now().timestamp_millis();
        let (day_start, day_end, _) = local_day_utc_bounds(now);

        let (_, snap) = self.boot.db.with_read(generation, |conn, _| {
            let mut t_stmt = conn
                .prepare("SELECT id FROM topics WHERE deleted_at IS NULL")
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
            let topic_ids: Vec<String> = t_stmt
                .query_map([], |r| r.get(0))
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();

            let mut valid_lessons = 0usize;
            let mut completed_lessons = 0usize;
            let mut resume_topics = Vec::new();

            for tid in &topic_ids {
                let proj = load_topic_projection(conn, tid)?;
                valid_lessons += proj.valid_lessons as usize;
                completed_lessons += proj.completed_lessons as usize;

                let next_lesson = proj
                    .entities
                    .iter()
                    .find(|e| e.kind == "lesson" && e.status == "valid" && !e.completed)
                    .map(|e| e.id.clone());
                let next_summary = find_first_incomplete_summary_chapter(conn, tid);
                let has_eligible_practice = count_eligible_practice_for_topic(conn, tid) > 0;
                let seq: i64 = conn
                    .query_row("SELECT interaction_seq FROM topic_access WHERE topic_id = ?1", [tid], |r| r.get(0))
                    .unwrap_or(0);

                resume_topics.push(TopicResumeCandidate {
                    topic_id: tid.clone(),
                    has_readable: proj.valid_lessons > 0,
                    has_eligible_practice,
                    next_lesson_id: next_lesson,
                    next_summary_chapter_id: next_summary,
                    next_practice_mode: if has_eligible_practice { Some("flashcard".into()) } else { None },
                    has_total_review: has_eligible_practice,
                    last_access_at: proj.last_access_at,
                    interaction_seq: seq,
                });
            }

            let progress_percent = compute_read_progress_percent(completed_lessons, valid_lessons)?;

            // Due & New & Extra flashcards strictly via RULE-GATE
            let (due_cards, due_topics, eligible_new, eligible_extra, total_cards, locked_cards, suspended_cards) =
                compute_library_flashcard_counts(conn, now)?;

            let reviewed_today_unique: usize = conn
                .query_row(
                    "SELECT COUNT(DISTINCT card_id) FROM review_events
                     WHERE undone_at IS NULL AND committed_at >= ?1 AND committed_at < ?2",
                    params![day_start, day_end],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0) as usize;

            let (g_due_sid, g_due_ready, g_due_wait, g_due_earliest) =
                inspect_global_session(conn, "global:due", now);
            let (g_new_sid, g_new_rem, _, _) = inspect_global_session(conn, "global:new", now);
            let (g_extra_sid, g_extra_rem, _, _) = inspect_global_session(conn, "global:extra", now);

            let daily_review = resolve_daily_review(&DailyReviewInput {
                global_due_session_id: g_due_sid,
                global_due_ready_unique: g_due_ready,
                global_due_waiting_unique: g_due_wait,
                global_due_earliest_wait_ms: g_due_earliest,
                library_due_count: due_cards,
                library_due_topic_count: due_topics,
                global_new_session_id: g_new_sid,
                global_new_remaining: g_new_rem,
                eligible_new_count: eligible_new,
                global_extra_session_id: g_extra_sid,
                global_extra_remaining: g_extra_rem,
                eligible_extra_count: eligible_extra,
                total_cards_in_library: total_cards,
                locked_cards_count: locked_cards,
                suspended_cards_count: suspended_cards,
            });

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
            let unfinished: Vec<UnfinishedSessionCandidate> = s_stmt
                .query_map([], |r| {
                    Ok(UnfinishedSessionCandidate {
                        session_id: r.get(0)?,
                        topic_id: r.get(1)?,
                        mode: r.get(2)?,
                        is_compatible: true,
                        last_interaction_at: r.get(3)?,
                        interaction_seq: r.get(4)?,
                    })
                })
                .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                .filter_map(Result::ok)
                .collect();

            let pending_jobs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM import_jobs WHERE state NOT IN ('completed', 'failed', 'cancelled', 'skipped')",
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
                .prepare("SELECT topic_id, last_access_at, interaction_seq FROM topic_access")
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
                if let Ok(tp) = load_topic_projection(conn, &row.topic_id) {
                    recent_topics.push(tp);
                }
            }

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
            })
        })?;
        Ok(snap)
    }

    /// Complete a lesson atomically after slides are seen (RULE-SEEN, Spec A §7).
    pub fn complete_lesson(
        &self,
        request_id: &str,
        generation: Option<&str>,
        lesson_id: &str,
        seen_slide_ids: &[Id],
    ) -> Result<(bool, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, done, events) = self.boot.db.with_write(
            request_id,
            generation,
            "complete_lesson",
            &json!({ "lesson_id": lesson_id, "seen_slide_ids": seen_slide_ids }),
            |ctx| {
                let (topic_id, chapter_id, cur_rev): (String, String, String) = ctx
                    .tx
                    .query_row(
                        "SELECT topic_id, parent_id, current_revision_id
                         FROM entities WHERE id = ?1 AND kind = 'lesson' AND deleted_at IS NULL",
                        [lesson_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy bài học."))?;

                let mut stmt = ctx
                    .tx
                    .prepare("SELECT id FROM entities WHERE parent_id = ?1 AND kind = 'slide' AND status = 'valid' AND deleted_at IS NULL")
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                let required_slides: Vec<String> = stmt
                    .query_map([lesson_id], |r| r.get(0))
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .filter_map(Result::ok)
                    .collect();
                drop(stmt);

                let seen_set: HashSet<&str> = seen_slide_ids.iter().map(|s| s.as_str()).collect();
                if !required_slides.is_empty() && required_slides.iter().any(|sid| !seen_set.contains(sid.as_str())) {
                    return Err(DomainError::new(
                        "SLIDES_NOT_ALL_SEEN",
                        "Cần xem đủ các slide bắt buộc trước khi hoàn thành bài học.",
                        false,
                    ));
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
                         FROM entities WHERE parent_id = ?1 AND kind = 'summary' AND deleted_at IS NULL LIMIT 1",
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
    ) -> Result<(SessionSnapshot, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let session_key = format!(
            "{}:{}:{}:{}:{}",
            scope_kind,
            topic_id.unwrap_or("all"),
            chapter_id.unwrap_or("all"),
            mode,
            game_type.unwrap_or(submode)
        );
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "start_or_resume_session",
            &json!({ "session_key": session_key, "mode": mode, "submode": submode }),
            |ctx| {
                // Pause any other currently active session so there is strictly 1 foreground lease
                let _ = ctx.tx.execute(
                    "UPDATE learning_sessions SET status = 'paused', lease_id = NULL WHERE status = 'active' AND session_key != ?1",
                    [&session_key],
                );

                // Resume existing unfinished session for exact key
                let existing_id: Option<String> = ctx
                    .tx
                    .query_row(
                        "SELECT id FROM learning_sessions WHERE session_key = ?1 AND status IN ('active', 'paused') ORDER BY started_at DESC LIMIT 1",
                        [&session_key],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;

                if let Some(sid) = existing_id {
                    let lease = Uuid::new_v4().to_string();
                    ctx.tx
                        .execute(
                            "UPDATE learning_sessions SET status = 'active', lease_id = ?1, session_version = session_version + 1, last_interaction_at = ?2 WHERE id = ?3",
                            params![&lease, now, &sid],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                    ctx.emit_event("learning.session_changed", json!({ "session_id": sid, "status": "active" }));
                    return load_session_snapshot(&ctx.tx, &sid, &self.active_quotes.lock().unwrap());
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
                             ORDER BY e.sort_order ASC, e.id ASC",
                        )
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    let rows: Vec<(String, String, String, String)> = stmt
                        .query_map(params![entity_kind, topic_id, chapter_id, game_type], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                        })
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                        .filter_map(Result::ok)
                        .collect();

                    for (eid, tid, rev, tpl) in rows {
                        match evaluate_entity_gate_from_db(&ctx.tx, &eid)? {
                            GateDecision::Eligible => {
                                if mode == "flashcard" {
                                    let sched = read_schedule(&ctx.tx, &eid)?;
                                    let include = match submode {
                                        "due" => sched.as_ref().map(|s| s.due_at_ms <= now).unwrap_or(false),
                                        "new" => sched.is_none(),
                                        "extra" => sched.is_some(),
                                        _ => true, // chapter scheduled: due + new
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
                            GateDecision::Unavailable { .. } => {}
                        }
                    }
                }

                if candidate_ids.is_empty() {
                    if !locked_missing.is_empty() {
                        return Err(DomainError::new(
                            "LEARNING_GATE_LOCKED",
                            "Cần hoàn thành bài học và tổng kết chương trước khi luyện tập.",
                            false,
                        )
                        .with_affected(locked_missing));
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
                    let qa_cands: Vec<QaCandidate> = candidate_ids
                        .iter()
                        .enumerate()
                        .map(|(i, (eid, _, _, _))| QaCandidate {
                            id: eid.clone(),
                            chapter_id: chapter_id.unwrap_or("ch").to_string(),
                            primary_ku_id: eid.clone(),
                            order: i as i64,
                            never_attempted: true,
                            last_independent_wrong: false,
                        })
                        .collect();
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

                ctx.emit_event(
                    "learning.session_changed",
                    json!({ "session_id": session_id, "mode": mode, "status": "active" }),
                );
                load_session_snapshot(&ctx.tx, &session_id, &self.active_quotes.lock().unwrap())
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
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();
        let (_, (snap, quote_opt), events) = self.boot.db.with_write(
            request_id,
            generation,
            "reveal_flashcard",
            &json!({ "session_id": session_id, "item_id": item_id }),
            |ctx| {
                let (card_id, rev_id, assisted): (String, String, i64) = ctx
                    .tx
                    .query_row(
                        "SELECT entity_id, revision_id, assisted FROM session_items WHERE id = ?1 AND session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy thẻ trong phiên."))?;

                ctx.tx
                    .execute(
                        "UPDATE session_items
                         SET phase = 'back', first_revealed_at = COALESCE(first_revealed_at, ?1), updated_at = ?1
                         WHERE id = ?2",
                        params![now, item_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let submode: String = ctx
                    .tx
                    .query_row("SELECT submode FROM learning_sessions WHERE id = ?1", [session_id], |r| r.get(0))
                    .unwrap_or_default();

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

                if let Some(ref q) = quote_opt {
                    self.active_quotes.lock().unwrap().insert(item_id.to_string(), q.clone());
                }

                let snap = load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())?;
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
        self.boot.require_ready_for_mutation()?;
        let (_, marked, events) = self.boot.db.with_write(
            request_id,
            generation,
            "mark_item_assisted",
            &json!({ "session_id": session_id, "item_id": item_id }),
            |ctx| {
                let first_revealed: Option<i64> = ctx
                    .tx
                    .query_row("SELECT first_revealed_at FROM session_items WHERE id = ?1 AND session_id = ?2", params![item_id, session_id], |r| r.get(0))
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .flatten();

                // F3-22: opening source AFTER first independent reveal does NOT retroactively mark assist
                if first_revealed.is_none() {
                    let now = WriteContext::now_ms();
                    ctx.tx
                        .execute("UPDATE session_items SET assisted = 1, updated_at = ?1 WHERE id = ?2", params![now, item_id])
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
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
        self.boot.require_ready_for_mutation()?;
        let rating = FsrsRating::from_u8(rating_u8)
            .ok_or_else(|| DomainError::invalid_input("rating", "rating must be 1..=4"))?;
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "grade_flashcard",
            &json!({ "session_id": session_id, "item_id": item_id, "rating": rating_u8 }),
            |ctx| {
                let (card_id, rev_id, phase, assisted, first_revealed): (String, String, String, i64, Option<i64>) = ctx
                    .tx
                    .query_row(
                        "SELECT entity_id, revision_id, phase, assisted, first_revealed_at
                         FROM session_items WHERE id = ?1 AND session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy thẻ."))?;

                if phase != "back" || first_revealed.is_none() {
                    return Err(DomainError::new("INVALID_STATE", "Phải lật thẻ trước khi đánh giá.", false));
                }

                let (scope_kind, topic_id, chapter_id, submode): (String, Option<String>, Option<String>, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, submode FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;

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
                    ctx.tx
                        .execute(
                            "UPDATE session_items SET phase = ?1, first_outcome = COALESCE(first_outcome, ?2), latest_outcome = ?2, updated_at = ?3 WHERE id = ?4",
                            params![next_phase, rating_label, now, item_id],
                        )
                        .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                } else {
                    let prev = read_schedule(&ctx.tx, &card_id)?;
                    let recall_rev: String = ctx
                        .tx
                        .query_row("SELECT COALESCE(recall_revision_id, current_revision_id) FROM entities WHERE id = ?1", [&card_id], |r| r.get(0))
                        .unwrap_or_else(|_| rev_id.clone());

                    let quote = self
                        .active_quotes
                        .lock()
                        .unwrap()
                        .remove(item_id)
                        .unwrap_or(quote_intervals(&ctx.generation_id, &card_id, &recall_rev, prev.as_ref(), now)?);
                    let next_sched = apply_quoted_rating(&quote, rating, prev.as_ref(), now)?;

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
                            "UPDATE session_items SET phase = 'resolved', first_outcome = COALESCE(first_outcome, ?1), latest_outcome = ?1, updated_at = ?2 WHERE id = ?3",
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

                    ctx.emit_event("learning.schedule_changed", json!({ "card_ids": [&card_id], "topic_ids": [topic_id] }));
                }

                // Advance cursor & check session full completion + RULE-PRACTICE chapter credit
                advance_or_finalize_session(ctx, session_id, &scope_kind, topic_id.as_deref(), chapter_id.as_deref(), "flashcard", now)?;
                load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())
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
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "undo_flashcard_grade",
            &json!({ "session_id": session_id }),
            |ctx| {
                let row = ctx
                    .tx
                    .query_row(
                        "SELECT id, card_id, occurrence_id, before_schedule_json, after_version
                         FROM review_events
                         WHERE session_id = ?1 AND undone_at IS NULL
                         ORDER BY committed_at DESC LIMIT 1",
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

                // Remove any waiting repeat appended for this card after the undone occurrence
                let occ_ord: i64 = ctx
                    .tx
                    .query_row("SELECT ordinal FROM session_items WHERE id = ?1", [&occ_id], |r| r.get(0))
                    .unwrap_or(0);
                let _ = ctx.tx.execute(
                    "DELETE FROM session_items WHERE session_id = ?1 AND entity_id = ?2 AND phase = 'waiting' AND ordinal > ?3",
                    params![session_id, &card_id, occ_ord],
                );
                ctx.tx
                    .execute("UPDATE session_items SET phase = 'back', latest_outcome = NULL, updated_at = ?1 WHERE id = ?2", params![now, &occ_id])
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                // Reopen session & revoke chapter credit granted by this session (F3-14)
                let _ = ctx.tx.execute(
                    "UPDATE practice_credits SET revoked_at = ?1 WHERE session_id = ?2 AND revoked_at IS NULL",
                    params![now, session_id],
                );
                let lease = Uuid::new_v4().to_string();
                ctx.tx
                    .execute(
                        "UPDATE learning_sessions SET status = 'active', lease_id = ?1, cursor_index = ?2, finished_at = NULL, session_version = session_version + 1 WHERE id = ?3",
                        params![&lease, occ_ord, session_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                ctx.emit_event("learning.schedule_changed", json!({ "card_ids": [&card_id], "undone_event_id": ev_id }));
                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "status": "active" }));
                load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())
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
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "submit_qa_answer",
            &json!({ "session_id": session_id, "item_id": item_id, "answer": answer_payload }),
            |ctx| {
                let (eid, rev_id, assisted, raw_payload): (String, String, i64, String) = ctx
                    .tx
                    .query_row(
                        "SELECT si.entity_id, si.revision_id, si.assisted, cr.payload_json
                         FROM session_items si
                         JOIN content_revisions cr ON cr.id = si.revision_id
                         WHERE si.id = ?1 AND si.session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy câu hỏi."))?;

                let tpl: TemplatePayload = serde_json::from_str(&raw_payload)
                    .map_err(|e| DomainError::new("CONTENT_INVALID", e.to_string(), false))?;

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
                             first_outcome = COALESCE(first_outcome, CASE WHEN ?3 = 'pending_self' THEN NULL ELSE ?3 END),
                             latest_outcome = ?3, updated_at = ?4
                         WHERE id = ?5",
                        params![next_phase, serde_json::to_string(answer_payload).unwrap(), outcome, now, item_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let _ = ctx.tx.execute(
                    "UPDATE learning_sessions
                     SET cursor_index = COALESCE((SELECT ordinal FROM session_items WHERE id = ?1), cursor_index),
                         last_interaction_at = ?2, session_version = session_version + 1
                     WHERE id = ?3",
                    params![item_id, now, session_id],
                );

                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "phase": next_phase }));
                load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())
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
                ctx.tx
                    .execute(
                        "UPDATE session_items SET phase = 'self_assessed', first_outcome = COALESCE(first_outcome, ?1), latest_outcome = ?1, updated_at = ?2 WHERE id = ?3 AND session_id = ?4",
                        params![level, now, item_id, session_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "phase": "self_assessed" }));
                load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())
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
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "submit_game_action",
            &json!({ "session_id": session_id, "item_id": item_id, "action": action_payload }),
            |ctx| {
                let (eid, rev_id, assisted, raw_payload): (String, String, i64, String) = ctx
                    .tx
                    .query_row(
                        "SELECT si.entity_id, si.revision_id, si.assisted, cr.payload_json
                         FROM session_items si
                         JOIN content_revisions cr ON cr.id = si.revision_id
                         WHERE si.id = ?1 AND si.session_id = ?2",
                        params![item_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Không tìm thấy vòng chơi."))?;

                let tpl: TemplatePayload = serde_json::from_str(&raw_payload)
                    .map_err(|e| DomainError::new("CONTENT_INVALID", e.to_string(), false))?;

                let is_correct = match tpl {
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
                    TemplatePayload::GT03 { correct_id, question_ref, .. } => {
                        let expected_id = if let Some(cid) = correct_id {
                            cid
                        } else if let Some(qref) = question_ref {
                            ctx.tx
                                .query_row(
                                    "SELECT cr.payload_json FROM entities e JOIN content_revisions cr ON cr.id = e.current_revision_id WHERE e.id = ?1",
                                    [&qref],
                                    |r| r.get::<_, String>(0),
                                )
                                .ok()
                                .and_then(|s| serde_json::from_str::<TemplatePayload>(&s).ok())
                                .and_then(|p| match p {
                                    TemplatePayload::QT01 { correct_id, .. } => Some(correct_id),
                                    _ => None,
                                })
                                .unwrap_or_default()
                        } else {
                            String::new()
                        };
                        action_payload.get("option_id").and_then(|v| v.as_str()) == Some(expected_id.as_str())
                    }
                    TemplatePayload::GT04 { mapping, .. } => {
                        let submitted: HashMap<String, String> = action_payload
                            .get("assignments")
                            .and_then(|v| v.as_object())
                            .map(|m| {
                                m.iter()
                                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                                    .collect()
                            })
                            .unwrap_or_default();
                        mapping
                            .as_ref()
                            .map(|exp| grade_game_complete(&submitted, exp))
                            .unwrap_or(false)
                    }
                    _ => return Err(DomainError::invalid_input("item", "not a mini game template")),
                };

                let outcome = if assisted == 1 {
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
                        params![&att_id, session_id, item_id, &eid, &rev_id, assisted, outcome, serde_json::to_string(action_payload).unwrap(), now],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                let next_phase = if is_correct { "resolved" } else { "feedback" };
                ctx.tx
                    .execute(
                        "UPDATE session_items
                         SET phase = ?1, first_outcome = COALESCE(first_outcome, ?2), latest_outcome = ?2, updated_at = ?3
                         WHERE id = ?4",
                        params![next_phase, outcome, now, item_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;

                if is_correct {
                    let (scope_kind, topic_id, chapter_id): (String, Option<String>, Option<String>) = ctx
                        .tx
                        .query_row("SELECT scope_kind, topic_id, chapter_id FROM learning_sessions WHERE id = ?1", [session_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                    advance_or_finalize_session(ctx, session_id, &scope_kind, topic_id.as_deref(), chapter_id.as_deref(), "game", now)?;
                }

                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "outcome": outcome }));
                load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())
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
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();
        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            "skip_session_item",
            &json!({ "session_id": session_id, "item_id": item_id }),
            |ctx| {
                ctx.tx
                    .execute(
                        "UPDATE session_items SET phase = 'skipped', skip_count = skip_count + 1, updated_at = ?1 WHERE id = ?2 AND session_id = ?3",
                        params![now, item_id, session_id],
                    )
                    .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
                let (scope_kind, topic_id, chapter_id, mode): (String, Option<String>, Option<String>, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, mode FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
                advance_or_finalize_session(ctx, session_id, &scope_kind, topic_id.as_deref(), chapter_id.as_deref(), &mode, now)?;
                ctx.emit_event("learning.session_changed", json!({ "session_id": session_id, "item_id": item_id, "phase": "skipped" }));
                load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())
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
        self.boot.require_ready_for_mutation()?;
        let now = Utc::now().timestamp_millis();

        let (_, snap, events) = self.boot.db.with_write(
            request_id,
            generation,
            if finish { "finish_session" } else { "pause_session" },
            &json!({ "session_id": session_id, "finish": finish, "active_segment_ms": active_segment_ms }),
            |ctx| {
                let (scope_kind, topic_id, chapter_id, mode): (String, Option<String>, Option<String>, String) = ctx
                    .tx
                    .query_row(
                        "SELECT scope_kind, topic_id, chapter_id, mode FROM learning_sessions WHERE id = ?1",
                        [session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("SESSION_NOT_FOUND", "Phiên học không tồn tại."))?;

                let is_reading = mode == "slide" || mode == "summary";
                let delta = compute_active_duration_delta_ms(active_segment_ms, true, is_reading);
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
                load_session_snapshot(&ctx.tx, session_id, &self.active_quotes.lock().unwrap())
            },
        )?;
        Ok((snap, events))
    }

    /// Report content issue (POP-26): logs issue, suspends entity on knowledge/answer_wrong,
    /// invalidates/skips current session occurrence & recomputes eligibility.
    pub fn report_content_issue(
        &self,
        request_id: &str,
        generation: Option<&str>,
        entity_id: &str,
        reason_code: &str,
        note: &str,
        session_id: Option<&str>,
        item_id: Option<&str>,
        skip_current: bool,
    ) -> Result<(Id, Vec<EventEnvelope<Value>>), DomainError> {
        self.boot.require_ready_for_mutation()?;
        let (_, issue_id, events) = self.boot.db.with_write(
            request_id,
            generation,
            "report_content_issue",
            &json!({ "entity_id": entity_id, "reason_code": reason_code, "note": note, "skip_current": skip_current }),
            |ctx| {
                let (topic_id, kind, cur_rev): (String, String, Option<String>) = ctx
                    .tx
                    .query_row("SELECT topic_id, kind, current_revision_id FROM entities WHERE id = ?1", [entity_id], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })
                    .optional()
                    .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
                    .ok_or_else(|| DomainError::not_found("CONTENT_NOT_FOUND", "Không tìm thấy nội dung báo lỗi."))?;

                let iid = Uuid::new_v4().to_string();
                let now = WriteContext::now_ms();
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
                }
                if let (Some(_sid), Some(it_id)) = (session_id, item_id) {
                    if suspend || skip_current {
                        let phase = if suspend { "invalidated" } else { "skipped" };
                        let _ = ctx.tx.execute("UPDATE session_items SET phase = ?1, updated_at = ?2 WHERE id = ?3", params![phase, now, it_id]);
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

fn evaluate_entity_gate_from_db(conn: &Connection, entity_id: &str) -> Result<GateDecision, DomainError> {
    let row = conn
        .query_row(
            "SELECT e.topic_id, e.parent_id, e.status, e.deleted_at, t.kind
             FROM entities e
             JOIN topics t ON t.id = e.topic_id
             WHERE e.id = ?1",
            [entity_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;

    let Some((_tid, parent_opt, status_s, deleted_at, kind_s)) = row else {
        return Ok(GateDecision::Unavailable {
            reason: "item_not_found".into(),
            affected_ids: vec![entity_id.to_string()],
        });
    };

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
    if topic_kind == TopicKind::Structured {
        if let Some(pid) = parent_opt {
            let ch_id: Option<String> = conn
                .query_row(
                    "SELECT CASE WHEN kind = 'chapter' THEN id ELSE parent_id END FROM entities WHERE id = ?1",
                    [&pid],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten();
            if let Some(cid) = ch_id {
                chapters_map.insert(cid.clone(), load_chapter_gate_snapshot(conn, &cid)?);
                required_chapters.push(cid);
            }
        }
    }

    // Load required KU dependencies
    let mut dep_stmt = conn
        .prepare(
            "SELECT cd.target_entity_id, cd.target_revision_id, target.status, target.deleted_at
             FROM entities owner
             JOIN content_dependencies cd ON cd.owner_revision_id = owner.current_revision_id
             JOIN entities target ON target.id = cd.target_entity_id
             WHERE owner.id = ?1 AND cd.dep_kind = 'ku'",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let deps: Vec<DependencyRequirement> = dep_stmt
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

    Ok(evaluate_learning_gate(&GateEvaluationInput {
        item_id: entity_id.to_string(),
        item_status: status,
        item_deleted: deleted_at.is_some(),
        topic_kind,
        required_chapter_ids: required_chapters,
        dependencies: deps,
        chapters: chapters_map,
        impacted_ku_ids: HashSet::new(),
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

    let summary_id: Option<String> = conn
        .query_row("SELECT id FROM entities WHERE parent_id = ?1 AND kind = 'summary' AND deleted_at IS NULL LIMIT 1", [chapter_id], |r| r.get(0))
        .optional()
        .ok()
        .flatten();

    let cp_row: Option<(i64, Option<i64>, String)> = conn
        .query_row(
            "SELECT ever_read_complete, summary_completed_at, compatible_ku_revisions_json FROM chapter_progress WHERE chapter_id = ?1",
            [chapter_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten();

    let (ever_complete, summary_done, ku_map) = match cp_row {
        Some((ev, sc, json_s)) => (
            ev == 1,
            sc.is_some(),
            serde_json::from_str::<HashMap<String, String>>(&json_s).unwrap_or_default(),
        ),
        None => (false, false, HashMap::new()),
    };

    Ok(ChapterGateSnapshot {
        chapter_id: chapter_id.to_string(),
        ever_read_complete: ever_complete,
        current_read_complete: ever_complete && missing_lessons.is_empty() && summary_done,
        missing_lesson_ids: missing_lessons,
        summary_missing: !summary_done,
        summary_id,
        learned_ku_revisions: ku_map,
    })
}

fn find_first_incomplete_summary_chapter(conn: &Connection, topic_id: &str) -> Option<Id> {
    let mut stmt = conn
        .prepare("SELECT id FROM entities WHERE topic_id = ?1 AND kind = 'chapter' AND deleted_at IS NULL ORDER BY sort_order ASC")
        .ok()?;
    let ch_ids: Vec<String> = stmt.query_map([topic_id], |r| r.get(0)).ok()?.filter_map(Result::ok).collect();
    for cid in ch_ids {
        if let Ok(snap) = load_chapter_gate_snapshot(conn, &cid) {
            if snap.missing_lesson_ids.is_empty() && snap.summary_missing {
                return Some(cid);
            }
        }
    }
    None
}

fn count_eligible_practice_for_topic(conn: &Connection, topic_id: &str) -> usize {
    let mut stmt = match conn.prepare(
        "SELECT id FROM entities WHERE topic_id = ?1 AND kind IN ('flashcard', 'question', 'game_content') AND deleted_at IS NULL",
    ) {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let ids: Vec<String> = stmt.query_map([topic_id], |r| r.get(0)).ok().into_iter().flatten().filter_map(Result::ok).collect();
    ids.iter()
        .filter(|id| matches!(evaluate_entity_gate_from_db(conn, id), Ok(GateDecision::Eligible)))
        .count()
}

fn compute_library_flashcard_counts(
    conn: &Connection,
    now_ms: i64,
) -> Result<(usize, usize, usize, usize, usize, usize, usize), DomainError> {
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.topic_id, e.status
             FROM entities e
             JOIN topics t ON t.id = e.topic_id AND t.deleted_at IS NULL
             WHERE e.kind = 'flashcard' AND e.deleted_at IS NULL",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let total = rows.len();
    let mut due_count = 0usize;
    let mut due_topics = HashSet::new();
    let mut eligible_new = 0usize;
    let mut eligible_extra = 0usize;
    let mut locked = 0usize;
    let mut suspended = 0usize;

    for (cid, tid, status) in rows {
        if status == "suspended" {
            suspended += 1;
            continue;
        }
        match evaluate_entity_gate_from_db(conn, &cid)? {
            GateDecision::Eligible => match read_schedule(conn, &cid)? {
                Some(sched) if sched.due_at_ms <= now_ms => {
                    due_count += 1;
                    due_topics.insert(tid);
                }
                Some(_) => {
                    eligible_extra += 1;
                }
                None => {
                    eligible_new += 1;
                }
            },
            GateDecision::Locked { .. } => locked += 1,
            GateDecision::Unavailable { .. } => {}
        }
    }
    Ok((due_count, due_topics.len(), eligible_new, eligible_extra, total, locked, suspended))
}

fn inspect_global_session(conn: &Connection, key: &str, now_ms: i64) -> (Option<Id>, usize, usize, Option<i64>) {
    let sid: Option<String> = conn
        .query_row(
            "SELECT id FROM learning_sessions WHERE session_key = ?1 AND status IN ('active', 'paused') ORDER BY started_at DESC LIMIT 1",
            [key],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let Some(sid) = sid else {
        return (None, 0, 0, None);
    };
    let mut stmt = match conn.prepare(
        "SELECT entity_id, phase, waiting_until FROM session_items WHERE session_id = ?1",
    ) {
        Ok(s) => s,
        Err(_) => return (Some(sid), 0, 0, None),
    };
    let rows: Vec<(String, String, Option<i64>)> = stmt
        .query_map([&sid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .collect();
    let mut ready_cards = HashSet::new();
    let mut wait_cards = HashSet::new();
    let mut earliest: Option<i64> = None;
    for (eid, phase, wait) in rows {
        if phase == "front" || phase == "back" || phase == "ready" {
            ready_cards.insert(eid);
        } else if phase == "waiting" {
            if let Some(w) = wait {
                if w <= now_ms {
                    ready_cards.insert(eid);
                } else {
                    wait_cards.insert(eid);
                    earliest = Some(earliest.map_or(w, |cur| cur.min(w)));
                }
            }
        }
    }
    (Some(sid), ready_cards.len(), wait_cards.len(), earliest)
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
    // Check if any ready/front/back items remain
    let next_ready: Option<i64> = ctx
        .tx
        .query_row(
            "SELECT ordinal FROM session_items
             WHERE session_id = ?1 AND (phase IN ('front', 'back', 'ready') OR (phase = 'waiting' AND waiting_until <= ?2))
             ORDER BY ordinal ASC LIMIT 1",
            params![session_id, now],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;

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
    if qualifies_for_chapter_practice_credit(scope, completed_full, planned_count, true) {
        if let (Some(tid), Some(cid)) = (topic_id, chapter_id) {
            let id = Uuid::new_v4().to_string();
            ctx.tx
                .execute(
                    "INSERT INTO practice_credits (id, topic_id, chapter_id, mode, session_id, mode_coverage_revision, granted_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'v1', ?6)",
                    params![&id, tid, cid, mode, session_id, now],
                )
                .map_err(|e| DomainError::new("COMMIT_FAILED", e.to_string(), true))?;
            ctx.emit_event("learning.progress_changed", json!({ "topic_id": tid, "chapter_id": cid, "credit_mode": mode }));
        }
    }
    Ok(())
}

fn compute_session_result_summary(conn: &Connection, session_id: &str) -> Result<SessionResultSummary, DomainError> {
    let planned_count: usize = conn
        .query_row("SELECT planned_count FROM learning_sessions WHERE id = ?1", [session_id], |r| r.get::<_, i64>(0))
        .unwrap_or(0) as usize;
    let mut stmt = conn
        .prepare("SELECT phase, assisted, first_outcome FROM session_items WHERE session_id = ?1")
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;
    let rows: Vec<(String, i64, Option<String>)> = stmt
        .query_map([session_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

    let mut processed = 0usize;
    let mut correct = 0usize;
    let mut wrong = 0usize;
    let mut assisted = 0usize;
    let mut skipped = 0usize;
    let mut self_assessed = 0usize;
    let mut has_unresolved = false;

    for (phase, ass, out_opt) in &rows {
        if *ass == 1 {
            assisted += 1;
        }
        match phase.as_str() {
            "resolved" | "feedback" | "self_assessed" => {
                processed += 1;
                match out_opt.as_deref() {
                    Some("correct" | "good" | "easy") => correct += 1,
                    Some("wrong" | "again" | "hard") => wrong += 1,
                    Some("self_correct" | "self_partial" | "self_wrong") => self_assessed += 1,
                    _ => {}
                }
            }
            "skipped" => {
                skipped += 1;
                has_unresolved = true;
            }
            "deferred" | "waiting" | "front" | "back" | "ready" | "self_compare" | "invalidated" => {
                has_unresolved = true;
            }
            _ => {}
        }
    }

    let can_undo_last: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM review_events WHERE session_id = ?1 AND undone_at IS NULL)",
            [session_id],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        == 1;

    Ok(SessionResultSummary {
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
fn redact_public_payload(raw: &Value, item_kind: &str, phase: &str) -> Value {
    let revealed = matches!(phase, "back" | "feedback" | "resolved" | "self_compare" | "self_assessed");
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
    }
    Value::Object(obj)
}

fn load_session_snapshot(
    conn: &Connection,
    session_id: &str,
    quotes: &HashMap<Id, IntervalQuote>,
) -> Result<SessionSnapshot, DomainError> {
    let row = conn
        .query_row(
            "SELECT id, session_key, scope_kind, topic_id, chapter_id, mode, submode, game_type,
                    status, session_version, lease_id, cursor_index, planned_count, active_duration_ms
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
                    si.first_outcome, si.latest_outcome, COALESCE(cr.payload_json, '{}')
             FROM session_items si
             LEFT JOIN content_revisions cr ON cr.id = si.revision_id
             WHERE si.session_id = ?1
             ORDER BY si.ordinal ASC",
        )
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?;

    let items: Vec<SessionItemView> = stmt
        .query_map([session_id], |r| {
            let id: String = r.get(0)?;
            let kind: String = r.get(4)?;
            let phase: String = r.get(5)?;
            let raw_s: String = r.get(12)?;
            let raw_v: Value = serde_json::from_str(&raw_s).unwrap_or(json!({}));
            let public_payload = redact_public_payload(&raw_v, &kind, &phase);
            Ok(SessionItemView {
                quote: quotes.get(&id).cloned(),
                id,
                ordinal: r.get(1)?,
                entity_id: r.get(2)?,
                revision_id: r.get(3)?,
                item_kind: kind,
                phase,
                assisted: r.get::<_, i64>(6)? == 1,
                skip_count: r.get(7)?,
                first_revealed: r.get::<_, Option<i64>>(8)?.is_some(),
                waiting_until: r.get(9)?,
                first_outcome: r.get(10)?,
                latest_outcome: r.get(11)?,
                public_payload,
            })
        })
        .map_err(|e| DomainError::new("READ_FAILED", e.to_string(), true))?
        .filter_map(Result::ok)
        .collect();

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_services::import_service::{ImportService, StartImportPayload};
    use crate::app_services::library_service::LibraryService;
    use tempfile::tempdir;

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
            .start_or_resume_session("rs0", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, None)
            .unwrap_err();
        assert_eq!(lock_err.code, "LEARNING_GATE_LOCKED");

        // 2. Complete lesson & chapter summary -> unlocks Gate!
        lrn.complete_lesson("rl1", Some(&gen), &les_id, &slide_ids).unwrap();
        lrn.complete_chapter_summary("rsum1", Some(&gen), &ch_id).unwrap();

        // 3. Start flashcard session -> answer MUST be redacted before reveal!
        let (sess, _) = lrn
            .start_or_resume_session("rs1", Some(&gen), "chapter", Some(&tid), Some(&ch_id), "flashcard", "scheduled", None, None)
            .unwrap();
        assert!(!sess.items.is_empty());
        let first_item = &sess.items[0];
        assert!(first_item.public_payload.get("definition").is_none());
        assert!(first_item.public_payload.get("answer").is_none());

        // 4. Reveal -> returns back answer + FSRS 6.6.2 IntervalQuote
        let (revealed, _) = lrn.reveal_flashcard("rrev1", Some(&gen), &sess.id, &first_item.id).unwrap();
        assert!(revealed.items[0].quote.is_some());

        // 5. Grade Good (3) -> creates schedule & review_event, then Undo -> restores New (no row) (F3-14)!
        let (graded, _) = lrn.grade_flashcard("rgr1", Some(&gen), &sess.id, &first_item.id, 3).unwrap();
        assert_eq!(graded.items[0].phase, "resolved");

        let (undone, _) = lrn.undo_flashcard_grade("rundo1", Some(&gen), &sess.id).unwrap();
        assert_eq!(undone.items[0].phase, "back");

        // 6. Dashboard reflects 100% reading progress and reviewed_today = 0 after undo!
        let dash = lrn.get_dashboard_snapshot(Some(&gen)).unwrap();
        assert_eq!(dash.progress_percent, Some(100));
        assert_eq!(dash.reviewed_today_unique, 0);

        // 7. Skip session item updates phase to skipped & advances/finalizes cleanly
        let (skipped_snap, _) = lrn.skip_session_item("rskip1", Some(&gen), &sess.id, &first_item.id).unwrap();
        assert!(skipped_snap.items.iter().any(|i| i.id == first_item.id && i.phase == "skipped"));
    }
}
