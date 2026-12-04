use knowledge_desktop_lib::app_services::{
    bootstrap::AppBootstrap,
    learning_service::{LearningService, SessionSnapshot},
    library_service::LibraryService,
};
use serde_json::{json, Value};
use std::{sync::Arc, time::Instant};
use tempfile::{tempdir, TempDir};

struct Fixture {
    _dir: TempDir,
    boot: Arc<AppBootstrap>,
    learn: LearningService,
    lib: LibraryService,
    topic: String,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let boot = Arc::new(
            AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap(),
        );
        let lib = LibraryService::new(boot.clone());
        let topic = lib
            .create_topic("t", None, "Practice", "", None)
            .unwrap()
            .0
            .id;
        Self {
            _dir: dir,
            learn: LearningService::new(boot.clone()),
            lib,
            boot,
            topic,
        }
    }
    fn add(&self, id: &str, payload: Value) -> String {
        self.lib
            .create_practice_entity(
                id,
                None,
                &self.topic,
                None,
                id,
                &serde_json::from_value(payload).unwrap(),
            )
            .unwrap()
            .0
            .id
    }
    fn start(&self, mode: &str, sub: &str, game: Option<&str>) -> SessionSnapshot {
        self.learn
            .start_or_resume_session(
                "start",
                None,
                "topic",
                Some(&self.topic),
                None,
                mode,
                sub,
                game,
                None,
                None,
            )
            .unwrap()
            .0
    }
}
fn quiz() -> Value {
    json!({"template_id":"Q-T01","question":"Which?","options":[{"id":"opt-correct","text":"Yes"},{"id":"no","text":"No"}],"correct_id":"opt-correct"})
}
#[test]
fn public_choices_and_submitted_answer_survive_resume() {
    let f = Fixture::new();
    f.add("q", quiz());
    let s = f.start("qa", "default", None);
    let i = &s.items[0];
    assert!(serde_json::to_value(i)
        .unwrap()
        .get("submitted_answer")
        .is_none());
    let options = i.public_payload["options"].as_array().unwrap();
    let chosen = options.iter().find(|o| o["text"] == "Yes").unwrap()["id"].clone();
    assert!(uuid::Uuid::parse_str(chosen.as_str().unwrap()).is_ok());
    assert!(f
        .learn
        .submit_qa_answer(
            "forged",
            None,
            &s.id,
            &i.id,
            &json!({"option_id":"opt-correct"})
        )
        .is_err());
    let resumed = f
        .learn
        .start_or_resume_session(
            "resume",
            None,
            "topic",
            Some(&f.topic),
            None,
            "qa",
            "default",
            None,
            None,
            Some(&s.id),
        )
        .unwrap()
        .0;
    assert_eq!(resumed.items[0].public_payload, i.public_payload);
    let answer = json!({"option_id":chosen});
    let done = f
        .learn
        .submit_qa_answer("submit", None, &s.id, &i.id, &answer)
        .unwrap()
        .0;
    assert_eq!(done.items[0].first_outcome.as_deref(), Some("correct"));
    assert_eq!(done.items[0].public_payload["correct_id"], chosen);
    assert_eq!(
        serde_json::to_value(&done.items[0]).unwrap()["submitted_answer"],
        answer
    );
}
#[test]
fn mixed_game_rejected_by_authoring_and_excluded_from_legacy_queue() {
    let f = Fixture::new();
    let q = f.add("q", quiz());
    let raw = json!({"template_id":"G-T03","question_ref":q,"options":[],"correct_id":"bogus"});
    assert!(f
        .lib
        .create_practice_entity(
            "bad",
            None,
            &f.topic,
            None,
            "Bad",
            &serde_json::from_value(raw.clone()).unwrap()
        )
        .is_err());
    let g = f.add("g", json!({"template_id":"G-T03","question_ref":q}));
    {
        let conn = f.boot.db.lock_writer().unwrap();
        conn.execute("INSERT INTO content_revisions(id,entity_id,origin,title,payload_json,payload_hash,semantic_hash,created_at) VALUES ('legacy',?1,'source','legacy',?2,'hash','hash',1)",rusqlite::params![g,raw.to_string()]).unwrap();
        conn.execute(
            "UPDATE entities SET current_revision_id='legacy' WHERE id=?1",
            [g],
        )
        .unwrap();
    }
    let err = f
        .learn
        .start_or_resume_session(
            "try",
            None,
            "topic",
            Some(&f.topic),
            None,
            "game",
            "default",
            Some("G-T03"),
            None,
            None,
        )
        .unwrap_err();
    assert_eq!(err.code, "NO_ELIGIBLE_CONTENT");
    assert_eq!(
        err.details.unwrap()["unavailable_reason"],
        "invalid_quiz_payload"
    );
    let detail = f.lib.get_topic_detail(None, &f.topic).unwrap();
    assert!(detail.entities.iter().any(|e| e.id == q));
}
#[test]
fn flashcard_counts_distinguish_waiting_and_undone() {
    let f = Fixture::new();
    f.add(
        "c",
        json!({"template_id":"F-T01","question":"A","answer":"B"}),
    );
    let s = f.start("flashcard", "scheduled", None);
    let i = &s.items[0];
    f.learn
        .reveal_flashcard("back", None, &s.id, &i.id)
        .unwrap();
    let grade = f
        .learn
        .grade_flashcard("rate", None, &s.id, &i.id, 1)
        .unwrap()
        .0;
    assert_eq!(
        serde_json::to_value(&grade.result_summary).unwrap()["flashcard_counts"],
        json!({"graded_unique":1,"again_hard":1,"good_easy":0,"practiced_unique":0})
    );
    let undo = f.learn.undo_flashcard_grade("undo", None, &s.id).unwrap().0;
    assert_eq!(
        serde_json::to_value(&undo.result_summary).unwrap()["flashcard_counts"]["graded_unique"],
        0
    );
}
#[test]
fn paused_report_cannot_skip_without_time_context() {
    let f = Fixture::new();
    let id = f.add(
        "c",
        json!({"template_id":"F-T01","question":"A","answer":"B"}),
    );
    let s = f.start("flashcard", "scheduled", None);
    f.learn
        .finish_or_pause_session("pause", None, &s.id, false, 0)
        .unwrap();
    let issue = f.learn.report_content_issue(
        "report",
        None,
        &id,
        "unclear",
        "",
        Some(&s.id),
        Some(&s.items[0].id),
        true,
    );
    assert!(issue.is_err());
    let conn = f.boot.db.lock_writer().unwrap();
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM review_issues", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        conn.query_row(
            "SELECT phase FROM session_items WHERE id=?1",
            [&s.items[0].id],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "front"
    );
}
#[test]
#[ignore = "explicit SQL count/timing comparison"]
fn gate_query_scaling() {
    use rusqlite::ffi;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SQL: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn trace(
        _: u32,
        _: *mut std::ffi::c_void,
        _: *mut std::ffi::c_void,
        _: *mut std::ffi::c_void,
    ) -> i32 {
        SQL.fetch_add(1, Ordering::Relaxed);
        0
    }
    for size in [10, 100, 500] {
        let f = Fixture::new();
        for n in 0..size {
            f.add(
                &format!("c{n}"),
                json!({"template_id":"F-T01","question":"Q","answer":"A"}),
            );
        }
        unsafe {
            ffi::sqlite3_trace_v2(
                f.boot.db.lock_writer().unwrap().handle(),
                ffi::SQLITE_TRACE_STMT as u32,
                Some(trace),
                std::ptr::null_mut(),
            );
        }
        for action in ["dashboard", "start"] {
            SQL.store(0, Ordering::Relaxed);
            let begin = Instant::now();
            if action == "dashboard" {
                let d = f.learn.get_dashboard_snapshot(None).unwrap();
                assert_eq!(d.active_topic_count, 1);
            } else {
                let s = f.start("flashcard", "scheduled", None);
                assert_eq!(s.planned_count, size.min(50));
            }
            println!(
                "GATE {action} size={size} statements={} elapsed_us={}",
                SQL.load(Ordering::Relaxed),
                begin.elapsed().as_micros()
            );
        }
        unsafe {
            ffi::sqlite3_trace_v2(
                f.boot.db.lock_writer().unwrap().handle(),
                0,
                None,
                std::ptr::null_mut(),
            );
        }
    }
}

#[test]
fn retry_uses_terminal_source_first_outcome_and_fresh_ids() {
    let f = Fixture::new();
    let q = f.add("q", quiz());
    let g = f.add("g", json!({"template_id":"G-T03","question_ref":q}));
    let source = f.start("game", "practice", Some("G-T03"));
    let first = &source.items[0];
    let choose = |label: &str| {
        first.public_payload["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["text"] == label)
            .unwrap()["id"]
            .clone()
    };
    let retry = |request: &str, sid: &str, fresh: bool| {
        f.learn.start_or_resume_session_with_options(
            request,
            None,
            "retry",
            Some(&f.topic),
            None,
            "game",
            "practice",
            Some("G-T03"),
            None,
            None,
            false,
            fresh,
            Some(sid),
        )
    };
    assert!(retry("unfinished", &source.id, false).is_err());
    f.learn
        .submit_game_action(
            "miss",
            None,
            &source.id,
            &first.id,
            &json!({"option_id":choose("No")}),
        )
        .unwrap();
    let done = f
        .learn
        .submit_game_action(
            "hit",
            None,
            &source.id,
            &first.id,
            &json!({"option_id":choose("Yes")}),
        )
        .unwrap()
        .0;
    assert_eq!(done.status, "completed_full");
    assert_eq!(done.result_summary.unwrap().independent_wrong, 1);
    let (r, _) = retry("retry", &source.id, false).unwrap();
    assert_eq!(r.items[0].entity_id, g);
    assert!(r
        .session_key
        .ends_with(&format!(":retry-source:{}", source.id)));
    assert_eq!(retry("continue", &source.id, false).unwrap().0.id, r.id);
    f.boot.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_pause BEFORE UPDATE OF status ON learning_sessions WHEN OLD.status='active' AND NEW.status='paused' BEGIN SELECT RAISE(ABORT,'pause failed');END").unwrap();
    let before = f.boot.db.current_meta().unwrap().data_revision;
    assert!(retry("fresh", &source.id, true).is_err());
    assert_eq!(f.boot.db.current_meta().unwrap().data_revision, before);
    f.boot
        .db
        .lock_writer()
        .unwrap()
        .execute_batch("DROP TRIGGER fail_pause")
        .unwrap();
    let (fresh, _) = retry("fresh", &source.id, true).unwrap();
    assert_eq!(
        retry("resume-fresh", &source.id, false).unwrap().0.id,
        fresh.id
    );
    assert_ne!(fresh.id, r.id);
    assert_ne!(fresh.items[0].public_payload, r.items[0].public_payload);
    assert_eq!(
        f.boot
            .db
            .lock_writer()
            .unwrap()
            .query_row(
                "SELECT status FROM learning_sessions WHERE id=?1",
                [&r.id],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "paused"
    );
    let before = f.boot.db.current_meta().unwrap().data_revision;
    assert_eq!(retry("fresh", &source.id, true).unwrap().0.id, fresh.id);
    assert!(f
        .learn
        .start_or_resume_session_with_options(
            "bad",
            None,
            "retry",
            Some(&f.topic),
            None,
            "game",
            "practice",
            Some("G-T03"),
            None,
            Some(&r.id),
            true,
            true,
            Some(&source.id)
        )
        .is_err());
    assert_eq!(f.boot.db.current_meta().unwrap().data_revision, before);
    assert!(f
        .learn
        .submit_game_action(
            "foreign",
            None,
            &fresh.id,
            &fresh.items[0].id,
            &json!({"option_id":choose("Yes")})
        )
        .is_err());
}

#[test]
fn repeated_rating_summary_uses_latest_live_event_and_extra_counts_only_practice() {
    let f = Fixture::new();
    f.add(
        "c",
        json!({"template_id":"F-T01","question":"Q","answer":"A"}),
    );
    let s = f.start("flashcard", "scheduled", None);
    f.learn
        .reveal_flashcard("reveal", None, &s.id, &s.items[0].id)
        .unwrap();
    let first = f
        .learn
        .grade_flashcard("again", None, &s.id, &s.items[0].id, 1)
        .unwrap()
        .0;
    let repeat = first.items.iter().find(|i| i.phase == "waiting").unwrap();
    // Advance only this fixture's waiting deadline so the actual repeat grading flow can run.
    f.boot
        .db
        .lock_writer()
        .unwrap()
        .execute(
            "UPDATE session_items SET waiting_until=1 WHERE id=?1",
            [&repeat.id],
        )
        .unwrap();
    f.learn
        .reveal_flashcard("reveal-repeat", None, &s.id, &repeat.id)
        .unwrap();
    let done = f
        .learn
        .grade_flashcard("easy", None, &s.id, &repeat.id, 4)
        .unwrap()
        .0;
    let c = done.result_summary.unwrap().flashcard_counts.unwrap();
    assert_eq!(
        (
            c.graded_unique,
            c.good_easy,
            c.again_hard,
            c.practiced_unique
        ),
        (1, 1, 0, 0)
    );
    let undo = f.learn.undo_flashcard_grade("undo", None, &s.id).unwrap().0;
    let c = undo.result_summary.unwrap().flashcard_counts.unwrap();
    assert_eq!((c.graded_unique, c.good_easy, c.again_hard), (1, 0, 1));
    let extra = f
        .learn
        .start_or_resume_session(
            "extra",
            None,
            "topic",
            Some(&f.topic),
            None,
            "flashcard",
            "extra",
            None,
            None,
            None,
        )
        .unwrap()
        .0;
    f.learn
        .reveal_flashcard("reveal-extra", None, &extra.id, &extra.items[0].id)
        .unwrap();
    let done = f
        .learn
        .grade_flashcard("extra-easy", None, &extra.id, &extra.items[0].id, 4)
        .unwrap()
        .0;
    let c = done.result_summary.unwrap().flashcard_counts.unwrap();
    assert_eq!(
        (
            c.graded_unique,
            c.good_easy,
            c.again_hard,
            c.practiced_unique
        ),
        (0, 0, 0, 1)
    );
}

#[test]
fn blocked_summary_prevents_undo_and_dashboard_resume_without_rewriting_grade() {
    use knowledge_desktop_lib::app_services::import_service::{ImportService, StartImportPayload};
    use knowledge_desktop_lib::domain::resume::ResumeActionKind;
    let f = Fixture::new();
    let path = f._dir.path().join("chapter.md");
    std::fs::write(&path,"# Chương Một\n## Bài Một\nThuật toán là tập hợp hữu hạn các bước xử lý có thứ tự để giải quyết bài toán.\n").unwrap();
    let imp = ImportService::new(f.boot.clone());
    let handles = imp.register_native_paths(&[path]);
    let jobs = imp
        .start_import(
            "import",
            None,
            &StartImportPayload {
                handle_ids: vec![handles[0].handle_id.clone()],
                target_mode: "separate".into(),
                target_folder_id: None,
                target_topic_id: None,
                group_title: None,
            },
        )
        .unwrap()
        .0;
    let topic = imp
        .process_job(&jobs.job_ids[0])
        .unwrap()
        .0
        .published_topic_ids[0]
        .clone();
    let detail = f.lib.get_topic_detail(None, &topic).unwrap();
    for lesson in detail.entities.iter().filter(|e| e.kind == "lesson") {
        let slides = detail
            .entities
            .iter()
            .filter(|e| e.kind == "slide" && e.parent_id.as_ref() == Some(&lesson.id))
            .map(|e| e.id.clone())
            .collect::<Vec<_>>();
        f.learn
            .complete_lesson(&format!("read-{}", lesson.id), None, &lesson.id, &slides)
            .unwrap();
    }
    let chapter = &detail
        .entities
        .iter()
        .find(|e| e.kind == "chapter")
        .unwrap()
        .id;
    let summary = &detail
        .entities
        .iter()
        .find(|e| e.kind == "summary")
        .unwrap()
        .id;
    f.learn
        .record_topic_access("access", None, &topic, "study")
        .unwrap();
    assert_eq!(
        f.learn.get_dashboard_snapshot(None).unwrap().resume.action,
        ResumeActionKind::StartSummary
    );
    f.learn
        .complete_chapter_summary("sum", None, chapter)
        .unwrap();
    let s = f
        .learn
        .start_or_resume_session(
            "start",
            None,
            "chapter",
            Some(&topic),
            Some(chapter),
            "flashcard",
            "scheduled",
            None,
            Some(1),
            None,
        )
        .unwrap()
        .0;
    f.learn
        .reveal_flashcard("reveal", None, &s.id, &s.items[0].id)
        .unwrap();
    let rated = f
        .learn
        .grade_flashcard("rate", None, &s.id, &s.items[0].id, 4)
        .unwrap()
        .0;
    assert!(rated.result_summary.unwrap().can_undo_last);
    f.learn
        .report_content_issue(
            "block",
            None,
            summary,
            "answer_wrong",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    assert_ne!(
        f.learn.get_dashboard_snapshot(None).unwrap().resume.action,
        ResumeActionKind::StartSummary
    );
    let history = f
        .learn
        .start_or_resume_session(
            "history",
            None,
            "chapter",
            Some(&topic),
            Some(chapter),
            "flashcard",
            "scheduled",
            None,
            None,
            Some(&s.id),
        )
        .unwrap()
        .0;
    assert!(!history.result_summary.unwrap().can_undo_last);
    let before = f.boot.db.current_meta().unwrap();
    assert!(f.learn.undo_flashcard_grade("undo", None, &s.id).is_err());
    assert_eq!(
        before.data_revision,
        f.boot.db.current_meta().unwrap().data_revision
    );
    let conn = f.boot.db.lock_writer().unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM review_events WHERE session_id=?1 AND undone_at IS NULL",
            [s.id],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}

#[test]
fn legacy_pending_presentations_upgrade_on_resume_and_receipts_replay() {
    let f = Fixture::new();
    f.add("q", quiz());
    let s = f.start("qa", "default", None);
    let item = &s.items[0];
    // This older pending item predates presentation_v1. Its unrelated snapshot data must survive.
    let extra = json!({"opaque_legacy_key":[42]});
    f.boot
        .db
        .lock_writer()
        .unwrap()
        .execute(
            "UPDATE session_items SET snapshot_json=?1 WHERE id=?2",
            rusqlite::params![extra.to_string(), item.id],
        )
        .unwrap();
    assert!(f
        .learn
        .submit_qa_answer(
            "early",
            None,
            &s.id,
            &item.id,
            &json!({"option_id":"opt-correct"})
        )
        .is_err());
    let resumed = f
        .learn
        .start_or_resume_session(
            "resume",
            None,
            "topic",
            Some(&f.topic),
            None,
            "qa",
            "default",
            None,
            None,
            Some(&s.id),
        )
        .unwrap()
        .0;
    let state: String = f
        .boot
        .db
        .lock_writer()
        .unwrap()
        .query_row(
            "SELECT snapshot_json FROM session_items WHERE id=?1",
            [&item.id],
            |r| r.get(0),
        )
        .unwrap();
    let state: Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["opaque_legacy_key"], extra["opaque_legacy_key"]);
    assert_eq!(state["presentation_v1"]["revision_id"], item.revision_id);
    let chosen = &resumed.items[0].public_payload["options"][0]["id"];
    let answer = json!({"option_id":chosen});
    let done = f
        .learn
        .submit_qa_answer("answer", None, &s.id, &item.id, &answer)
        .unwrap()
        .0;
    let before = f.boot.db.current_meta().unwrap().data_revision;
    let (replay, events) = f
        .learn
        .submit_qa_answer_checked(
            "answer",
            None,
            &s.id,
            &item.id,
            &answer,
            Some("stale"),
            Some(-1),
        )
        .unwrap();
    assert!(events.is_empty());
    assert_eq!(
        replay.items[0].submitted_answer,
        done.items[0].submitted_answer
    );
    assert_eq!(f.boot.db.current_meta().unwrap().data_revision, before);
}

#[test]
fn qa_feedback_echoes_boolean_text_and_blank_answers_with_nfc_grading() {
    for (kind, payload, answer, outcome) in [
        (
            "boolean",
            json!({"template_id":"Q-T02","statement":"Earth rotates","correct":true}),
            json!({"value":false}),
            "wrong",
        ),
        (
            "text",
            json!({"template_id":"Q-T03","question":"Explain","reference_answer":"Compare this","criteria":["Clarity"]}),
            json!({"text":"My words"}),
            "pending_self",
        ),
        (
            "cloze",
            json!({"template_id":"Q-T04","text":"A {{blank:b1}}","blanks":[{"id":"b1","accepted_answers":["điện áp"]}]}),
            json!({"blanks":{"b1":"  ĐIE\u{0323}\u{0302}N   A\u{0301}P  "}}),
            "correct",
        ),
    ] {
        let f = Fixture::new();
        f.add(kind, payload);
        let s = f.start("qa", "default", None);
        let item = &s.items[0];
        assert!(item.submitted_answer.is_none());
        let done = f
            .learn
            .submit_qa_answer("submit", None, &s.id, &item.id, &answer)
            .unwrap()
            .0;
        assert_eq!(done.items[0].submitted_answer, Some(answer.clone()));
        assert_eq!(done.items[0].latest_outcome.as_deref(), Some(outcome));
        if kind == "text" {
            let rated = f
                .learn
                .submit_self_assessment("assess", None, &s.id, &item.id, "self_wrong")
                .unwrap()
                .0;
            assert_eq!(rated.items[0].submitted_answer, Some(answer));
            assert!(f
                .learn
                .submit_self_assessment("again", None, &s.id, &item.id, "self_correct")
                .is_err());
        }
    }
}

#[test]
fn old_linked_choices_and_retry_do_not_grade_changed_reference_revisions() {
    let f = Fixture::new();
    let q = f.add("q", quiz());
    let g = f.add("g", json!({"template_id":"G-T03","question_ref":q}));
    let s = f.start("game", "practice", Some("G-T03"));
    let item = &s.items[0];
    let pick = |label: &str| {
        item.public_payload["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["text"] == label)
            .unwrap()["id"]
            .clone()
    };
    f.learn
        .submit_game_action(
            "miss",
            None,
            &s.id,
            &item.id,
            &json!({"option_id":pick("No")}),
        )
        .unwrap();
    let done = f
        .learn
        .submit_game_action(
            "solve",
            None,
            &s.id,
            &item.id,
            &json!({"option_id":pick("Yes")}),
        )
        .unwrap()
        .0;
    assert_eq!(done.items[0].first_outcome.as_deref(), Some("wrong"));
    let active = f
        .learn
        .start_or_resume_session(
            "new",
            None,
            "topic",
            Some(&f.topic),
            None,
            "game",
            "practice",
            Some("G-T03"),
            None,
            None,
        )
        .unwrap()
        .0;
    let old_id = active.items[0].public_payload["options"][0]["id"].clone();
    let mut changed = quiz();
    changed["question"] = json!("A revised question?");
    changed["correct_id"] = json!("no");
    f.lib
        .publish_content_revision(
            "rev",
            None,
            &q,
            "q",
            &serde_json::from_value(changed).unwrap(),
        )
        .unwrap();
    let before = f.boot.db.current_meta().unwrap().data_revision;
    assert!(f
        .learn
        .submit_game_action(
            "stale",
            None,
            &active.id,
            &active.items[0].id,
            &json!({"option_id":old_id})
        )
        .is_err());
    let retry = f.learn.start_or_resume_session_with_options(
        "retry",
        None,
        "retry",
        Some(&f.topic),
        None,
        "game",
        "practice",
        Some("G-T03"),
        None,
        None,
        false,
        false,
        Some(&s.id),
    );
    assert_eq!(retry.unwrap_err().code, "NO_ELIGIBLE_CONTENT");
    assert_eq!(f.boot.db.current_meta().unwrap().data_revision, before);
    let conn = f.boot.db.lock_writer().unwrap();
    let row: String = conn
        .query_row(
            "SELECT snapshot_json FROM session_items WHERE entity_id=?1 AND session_id=?2",
            rusqlite::params![g, active.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(serde_json::from_str::<Value>(&row)
        .unwrap()
        .get("presentation_v1")
        .is_some());
}

#[test]
fn pre_upgrade_start_receipt_replays_without_inserting_maps_or_new_fields() {
    let f = Fixture::new();
    f.add("q", quiz());
    let s = f.start("qa", "default", None);
    let mut old = serde_json::to_value(&s).unwrap();
    old["items"][0]["public_payload"]["options"] = quiz()["options"].clone();
    old["items"][0]
        .as_object_mut()
        .unwrap()
        .remove("submitted_answer");
    old["result_summary"]
        .as_object_mut()
        .unwrap()
        .remove("flashcard_counts");
    {
        let conn = f.boot.db.lock_writer().unwrap();
        conn.execute(
            "UPDATE operation_log SET response_json=?1 WHERE request_id='start'",
            [old.to_string()],
        )
        .unwrap();
        conn.execute(
            "UPDATE session_items SET snapshot_json='{}' WHERE session_id=?1",
            [&s.id],
        )
        .unwrap();
    }
    let before = f.boot.db.current_meta().unwrap().data_revision;
    let (replay, events) = f
        .learn
        .start_or_resume_session_with_options(
            "start",
            None,
            "topic",
            Some(&f.topic),
            None,
            "qa",
            "default",
            None,
            None,
            None,
            false,
            false,
            None,
        )
        .unwrap();
    assert!(events.is_empty());
    assert_eq!(serde_json::to_value(replay).unwrap(), old);
    let conn = f.boot.db.lock_writer().unwrap();
    assert_eq!(
        conn.query_row(
            "SELECT snapshot_json FROM session_items WHERE session_id=?1",
            [&s.id],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "{}"
    );
    drop(conn);
    assert_eq!(f.boot.db.current_meta().unwrap().data_revision, before);
}

#[test]
fn cosmetic_linked_question_edit_preserves_public_choices_for_resume() {
    let f = Fixture::new();
    let question = f.add("linked-question", quiz());
    f.add("linked-game", json!({"template_id":"G-T03","question_ref":question}));
    let initial = f.start("game", "practice", Some("G-T03"));
    let mut updated = quiz();
    updated["explanation"] = json!("An updated explanation.");
    f.lib.publish_content_revision("cosmetic", None, &question, "Question", &serde_json::from_value(updated).unwrap()).unwrap();
    let refreshed = f.learn.start_or_resume_session("resume-cosmetic",None,"topic",Some(&f.topic),None,"game","practice",Some("G-T03"),None,Some(&initial.id)).unwrap().0;
    assert_eq!(refreshed.id, initial.id);
    assert_eq!(refreshed.items[0].public_payload["options"], initial.items[0].public_payload["options"]);
}

#[test]
fn retry_filters_wrong_questions_from_an_unfiltered_session() {
    let f = Fixture::new();
    let expected = f.add("multiple-choice", quiz());
    f.add("true-false", json!({"template_id":"Q-T02","statement":"The sky is blue.","correct":true}));
    let source = f.start("qa", "default", None);
    assert_eq!(source.items.len(), 2);
    for item in &source.items {
        let answer = if item.entity_id == expected {
            let wrong = item.public_payload["options"].as_array().unwrap().iter()
                .find(|option| option["text"] == "No").unwrap();
            json!({"option_id":wrong["id"]})
        } else {
            json!({"value":false})
        };
        f.learn.submit_qa_answer(&format!("wrong-{}", item.id), None, &source.id, &item.id, &answer).unwrap();
    }
    let retry = f.learn.start_or_resume_session_with_options(
        "filtered-retry", None, "retry", Some(&f.topic), None, "qa", "default",
        Some("Q-T01"), None, None, false, false, Some(&source.id),
    ).unwrap().0;
    assert_eq!(retry.items.len(), 1);
    assert_eq!(retry.items[0].entity_id, expected);
    assert_ne!(retry.id, source.id);
}
