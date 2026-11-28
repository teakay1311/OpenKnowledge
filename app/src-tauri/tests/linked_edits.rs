use std::sync::Arc;

use knowledge_desktop_lib::{
    app_services::{
        bootstrap::AppBootstrap,
        import_service::{ImportService, StartImportPayload},
        learning_service::{LearningService, SessionSnapshot},
        library_service::LibraryService,
    },
    domain::types::{QaOption, TemplatePayload},
};
use rusqlite::OptionalExtension;
use serde_json::json;
use tempfile::TempDir;

struct StudyFixture {
    _dir: TempDir,
    boot: Arc<AppBootstrap>,
    learning: LearningService,
    library: LibraryService,
    generation: String,
    topic: String,
    chapter: String,
    lesson: String,
    card: String,
}

impl StudyFixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let boot = Arc::new(
            AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap(),
        );
        let library = LibraryService::new(boot.clone());
        let learning = LearningService::new(boot.clone());
        let import = ImportService::new(boot.clone());
        let markdown = dir.path().join("Fixture.md");
        std::fs::write(&markdown, "# Chu trình nước\n\n## Bay hơi\n\nĐịnh nghĩa: Bay hơi là quá trình nước lỏng chuyển thành hơi nước.\n\nĐịnh nghĩa: Ngưng tụ là quá trình hơi nước chuyển thành nước lỏng.\n").unwrap();
        let handle = &import.register_native_paths(&[markdown])[0];
        let generation = boot.db.current_meta().unwrap().generation_id;
        let (batch, _) = import
            .start_import(
                "import",
                Some(&generation),
                &StartImportPayload {
                    handle_ids: vec![handle.handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        let (job, _) = import.process_job(&batch.job_ids[0]).unwrap();
        let topic = job.published_topic_ids[0].clone();
        let detail = library.get_topic_detail(Some(&generation), &topic).unwrap();
        let chapter = detail
            .entities
            .iter()
            .find(|e| e.kind == "chapter")
            .unwrap()
            .id
            .clone();
        let lesson = detail
            .entities
            .iter()
            .find(|e| e.kind == "lesson")
            .unwrap()
            .id
            .clone();
        let card = detail
            .entities
            .iter()
            .find(|e| e.template_id.as_deref() == Some("F-T02"))
            .unwrap()
            .id
            .clone();
        let slides = detail
            .entities
            .iter()
            .filter(|e| e.kind == "slide")
            .map(|e| e.id.clone())
            .collect::<Vec<_>>();
        learning
            .complete_lesson("lesson", Some(&generation), &lesson, &slides)
            .unwrap();
        learning
            .complete_chapter_summary("summary", Some(&generation), &chapter)
            .unwrap();
        Self {
            _dir: dir,
            boot,
            learning,
            library,
            generation,
            topic,
            chapter,
            lesson,
            card,
        }
    }

    fn edit_card(&self, request: &str, answer: Option<&str>) {
        let topic = self
            .library
            .get_topic_detail(Some(&self.generation), &self.topic)
            .unwrap();
        let card = topic.entities.iter().find(|e| e.id == self.card).unwrap();
        let original = serde_json::from_value::<TemplatePayload>(card.payload.clone()).unwrap();
        let TemplatePayload::FT02 {
            term,
            definition,
            example,
            ..
        } = original
        else {
            unreachable!()
        };
        let revised = TemplatePayload::FT02 {
            term,
            definition: answer.map_or(definition, str::to_owned),
            example,
            distinction: Some(format!("Giải thích {request}")),
        };
        self.library
            .publish_content_revision(
                request,
                Some(&self.generation),
                &self.card,
                &card.title,
                &revised,
            )
            .unwrap();
    }

    fn chapter_flashcards(&self, request: &str) -> SessionSnapshot {
        self.learning
            .start_or_resume_session(
                request,
                Some(&self.generation),
                "chapter",
                Some(&self.topic),
                Some(&self.chapter),
                "flashcard",
                "chapter_auto",
                None,
                None,
                None,
            )
            .unwrap()
            .0
    }

    fn schedule(&self) -> Option<(String, i64, i64, i64)> {
        self.boot.db.with_read(Some(&self.generation), |db, _| {
            Ok(db.query_row("SELECT recall_revision_id, schedule_version, due_at, reps FROM flashcard_schedules WHERE card_id = ?1",
                [&self.card], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))).optional().unwrap())
        }).unwrap().1
    }

    fn recall_id(&self) -> String {
        self.boot
            .db
            .with_read(Some(&self.generation), |db, _| {
                Ok(db
                    .query_row(
                        "SELECT recall_revision_id FROM entities WHERE id = ?1",
                        [&self.card],
                        |row| row.get(0),
                    )
                    .unwrap())
            })
            .unwrap()
            .1
    }

    fn reveal_and_grade(&self, prefix: &str, session: &SessionSnapshot) -> String {
        let item = session
            .items
            .iter()
            .find(|i| i.entity_id == self.card)
            .unwrap();
        let (reveal, _) = self
            .learning
            .reveal_flashcard(
                &format!("{prefix}-reveal"),
                Some(&self.generation),
                &session.id,
                &item.id,
            )
            .unwrap();
        assert_eq!(
            reveal
                .items
                .iter()
                .find(|i| i.id == item.id)
                .unwrap()
                .quote
                .as_ref()
                .unwrap()
                .recall_revision_id,
            self.recall_id()
        );
        self.learning
            .grade_flashcard(
                &format!("{prefix}-grade"),
                Some(&self.generation),
                &session.id,
                &item.id,
                3,
            )
            .unwrap();
        item.id.clone()
    }

    fn assert_undone(&self, item: &str) {
        self.boot.db.with_read(Some(&self.generation), |db, _| {
            let outcome: (String, bool) = db.query_row(
                "SELECT recall_revision_id, undone_at IS NOT NULL FROM review_events WHERE occurrence_id = ?1",
                [item], |row| Ok((row.get(0)?, row.get(1)?)),
            ).unwrap();
            assert_eq!(outcome, (db.query_row("SELECT recall_revision_id FROM entities WHERE id = ?1",
                [&self.card], |row| row.get(0)).unwrap(), true));
            Ok(())
        }).unwrap();
    }
}

#[test]
fn new_chapter_session_reveals_grades_and_undoes_after_cosmetic_edit() {
    let f = StudyFixture::new();
    let recall = f.recall_id();
    assert!(f.schedule().is_none());
    f.edit_card("cosmetic", None);
    assert_eq!(f.recall_id(), recall);
    let session = f.chapter_flashcards("start");
    let item = f.reveal_and_grade("first", &session);
    assert_eq!(f.schedule().unwrap().0, recall);
    f.learning
        .undo_flashcard_grade("undo", Some(&f.generation), &session.id)
        .unwrap();
    assert!(f.schedule().is_none());
    f.assert_undone(&item);
}

#[test]
fn paused_chapter_session_accepts_cosmetic_lineage_restores_schedule_and_rejects_semantic_edit() {
    let f = StudyFixture::new();
    let initial = f.chapter_flashcards("initial");
    f.reveal_and_grade("seed", &initial);
    f.learning
        .finish_or_pause_session("finish-seed", Some(&f.generation), &initial.id, true, 0)
        .unwrap();
    f.boot.db.lock_writer().unwrap().execute(
        "UPDATE flashcard_schedules SET due_at = 1, schedule_version = schedule_version + 1 WHERE card_id = ?1", [&f.card],
    ).unwrap();
    let before = f.schedule().unwrap();
    f.edit_card("cosmetic-one", None);
    let started = f.chapter_flashcards("start");
    let original = started
        .items
        .iter()
        .find(|i| i.entity_id == f.card)
        .unwrap();
    f.learning
        .finish_or_pause_session("pause", Some(&f.generation), &started.id, false, 0)
        .unwrap();
    f.edit_card("cosmetic-two", None);
    f.edit_card("cosmetic-three", None);
    assert_eq!(f.schedule().as_ref(), Some(&before));
    assert_eq!(
        f.learning
            .get_dashboard_snapshot(Some(&f.generation))
            .unwrap()
            .chapter_flashcard_review[&f.chapter]
            .session_id
            .as_deref(),
        Some(started.id.as_str())
    );
    let resumed = f.chapter_flashcards("resume");
    assert_eq!(resumed.id, started.id);
    assert_eq!(
        resumed
            .items
            .iter()
            .find(|i| i.entity_id == f.card)
            .unwrap()
            .id,
        original.id
    );
    let item = f.reveal_and_grade("second", &resumed);
    let graded = f.schedule().unwrap();
    assert!(graded.1 > before.1);
    f.learning
        .undo_flashcard_grade("undo", Some(&f.generation), &resumed.id)
        .unwrap();
    let after = f.schedule().unwrap();
    assert_eq!(
        (&after.0, after.2, after.3),
        (&before.0, before.2, before.3)
    );
    assert!(after.1 > graded.1);
    f.assert_undone(&item);

    f.edit_card("semantic", Some("Mục tiêu nhớ đã đổi."));
    assert!(f.schedule().is_none());
    assert!(f
        .learning
        .reveal_flashcard("old-item", Some(&f.generation), &resumed.id, &item)
        .is_err());
}

#[test]
fn linked_game_reads_retained_qt01_option_ids_after_publish() {
    let f = StudyFixture::new();
    let options = [
        ("old-a", "Chất rắn"),
        ("original-correct", "Hơi"),
        ("old-c", "Dung dịch"),
    ]
    .map(|(id, text)| QaOption {
        id: id.into(),
        text: text.into(),
    });
    let question = |options| TemplatePayload::QT01 {
        question: "Nước chuyển thành gì?".into(),
        options,
        correct_id: "original-correct".into(),
        explanation: None,
    };
    let (qt, _) = f
        .library
        .create_practice_entity(
            "qt",
            Some(&f.generation),
            &f.topic,
            Some(&f.lesson),
            "Trắc nghiệm",
            &question(options.to_vec()),
        )
        .unwrap();
    let (game, _) = f
        .library
        .create_practice_entity(
            "gt",
            Some(&f.generation),
            &f.topic,
            Some(&f.lesson),
            "Mini Game",
            &TemplatePayload::GT03 {
                question_ref: Some(qt.id.clone()),
                question: None,
                options: None,
                correct_id: None,
                explanation: None,
            },
        )
        .unwrap();
    let (revised, _) = f
        .library
        .publish_content_revision(
            "edit-qt",
            Some(&f.generation),
            &qt.id,
            "Trắc nghiệm",
            &question(options[1..].to_vec()),
        )
        .unwrap();
    assert_eq!(qt.id, revised.id);
    assert_eq!(revised.payload["correct_id"], "original-correct");
    let topic = f
        .library
        .get_topic_detail(Some(&f.generation), &f.topic)
        .unwrap();
    assert_eq!(
        topic
            .entities
            .iter()
            .find(|e| e.id == game.id)
            .unwrap()
            .payload["question_ref"],
        qt.id
    );
    let (session, _) = f
        .learning
        .start_or_resume_session(
            "start-game",
            Some(&f.generation),
            "chapter",
            Some(&f.topic),
            Some(&f.chapter),
            "game",
            "practice",
            Some("G-T03"),
            None,
            None,
        )
        .unwrap();
    let item = session
        .items
        .iter()
        .find(|i| i.entity_id == game.id)
        .unwrap();
    assert_eq!(item.public_payload["options"].as_array().unwrap().len(), 2);
    assert_eq!(item.public_payload["options"][0]["id"], "original-correct");
    assert!(item.public_payload.get("correct_id").is_none());
    let (graded, _) = f
        .learning
        .submit_game_action(
            "answer",
            Some(&f.generation),
            &session.id,
            &item.id,
            &json!({ "option_id": "original-correct" }),
        )
        .unwrap();
    assert_eq!(
        graded
            .items
            .iter()
            .find(|i| i.id == item.id)
            .unwrap()
            .latest_outcome
            .as_deref(),
        Some("correct")
    );
}

#[test]
fn cloze_draft_preserves_published_answers_and_reveal_only_exposes_published_blanks() {
    let f = StudyFixture::new();
    let published = json!({
        "template_id": "F-T03",
        "text": "Hai loại: {{blank:b}} và {{blank:a}}.",
        "blanks": [{"id": "b", "answer": "xanh"}, {"id": "a", "answer": "đỏ, vàng"}],
        "mapping": {"b": "xanh", "a": "đỏ, vàng"},
    });
    let (card, _) = f
        .library
        .create_practice_entity(
            "create-cloze",
            Some(&f.generation),
            &f.topic,
            Some(&f.lesson),
            "Cloze",
            &serde_json::from_value(published.clone()).unwrap(),
        )
        .unwrap();
    let mut draft = published.clone();
    draft["blanks"][0]["answer"] = json!("");
    draft["mapping"]["b"] = json!("");
    let draft_payload: TemplatePayload = serde_json::from_value(draft).unwrap();
    f.library
        .save_content_draft("draft", Some(&f.generation), &card.id, &draft_payload)
        .unwrap();
    assert_eq!(
        f.library
            .load_content_draft(Some(&f.generation), &card.id)
            .unwrap(),
        Some(draft_payload)
    );
    let detail = f
        .library
        .get_topic_detail(Some(&f.generation), &f.topic)
        .unwrap();
    assert_eq!(
        detail
            .entities
            .iter()
            .find(|e| e.id == card.id)
            .unwrap()
            .payload["blanks"],
        published["blanks"]
    );

    let session = f.chapter_flashcards("cloze-study");
    let item = session
        .items
        .iter()
        .find(|i| i.entity_id == card.id)
        .unwrap();
    assert!(!item.public_payload.to_string().contains("đỏ, vàng"));
    let (revealed, _) = f
        .learning
        .reveal_flashcard("cloze-flip", Some(&f.generation), &session.id, &item.id)
        .unwrap();
    let item = revealed.items.iter().find(|i| i.id == item.id).unwrap();
    assert_eq!(item.public_payload["blanks"], published["blanks"]);
    assert_eq!(item.public_payload["mapping"], published["mapping"]);
}

#[test]
fn manual_topic_is_standalone_practice_and_immediately_studyable() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(
        AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap(),
    );
    let library = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());
    let generation = boot.db.current_meta().unwrap().generation_id;

    let (topic, _) = library
        .create_topic("create-t", Some(&generation), "Tự soạn", "Ghi chú", None)
        .unwrap();
    assert_eq!(topic.kind, "standalone_practice");

    let payload = TemplatePayload::FT01 {
        question: "Câu hỏi tự soạn?".into(),
        answer: "Đáp án chuẩn".into(),
        explanation: None,
    };
    let (card, _) = library
        .create_practice_entity(
            "create-fc",
            Some(&generation),
            &topic.id,
            None,
            "Câu hỏi tự soạn?",
            &payload,
        )
        .unwrap();
    assert_eq!(card.kind, "flashcard");

    let (session, _) = learning
        .start_or_resume_session(
            "start-standalone",
            Some(&generation),
            "topic",
            Some(&topic.id),
            None,
            "flashcard",
            "new",
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(session.items.len(), 1);
    assert_eq!(session.items[0].entity_id, card.id);
}

#[test]
fn zombie_session_closes_when_invalidated_and_max_count_zero_is_rejected() {
    let f = StudyFixture::new();
    // max_count = Some(0) rejected (BUG-29)
    let zero_res = f.learning.start_or_resume_session(
        "zero-cap",
        Some(&f.generation),
        "chapter",
        Some(&f.topic),
        Some(&f.chapter),
        "flashcard",
        "chapter_auto",
        None,
        Some(0),
        None,
    );
    assert!(zero_res.is_err());

    // Single-item Q-T01 session closes automatically when its only entity is semantically edited (BUG-03)
    let qt_payload = TemplatePayload::QT01 {
        question: "Câu duy nhất?".into(),
        options: vec![
            QaOption {
                id: "a".into(),
                text: "Đúng".into(),
            },
            QaOption {
                id: "b".into(),
                text: "Sai".into(),
            },
        ],
        correct_id: "a".into(),
        explanation: None,
    };
    let (qt, _) = f
        .library
        .create_practice_entity(
            "qt-single",
            Some(&f.generation),
            &f.topic,
            Some(&f.lesson),
            "Q1",
            &qt_payload,
        )
        .unwrap();
    let (sess, _) = f
        .learning
        .start_or_resume_session(
            "qa-single",
            Some(&f.generation),
            "chapter",
            Some(&f.topic),
            Some(&f.chapter),
            "qa",
            "practice",
            Some("Q-T01"),
            Some(1),
            None,
        )
        .unwrap();
    assert_eq!(sess.items.len(), 1);
    let only_qid = sess.items[0].entity_id.clone();

    // Edit that single Q-T01 semantically so the active item is invalidated
    let mut edited = qt_payload.clone();
    if let TemplatePayload::QT01 {
        ref mut correct_id, ..
    } = edited
    {
        *correct_id = "b".into();
    }
    f.library
        .publish_content_revision("edit-single", Some(&f.generation), &only_qid, "Q1", &edited)
        .unwrap();

    let status: String = f
        .boot
        .db
        .with_read(Some(&f.generation), |db, _| {
            Ok(db
                .query_row(
                    "SELECT status FROM learning_sessions WHERE id = ?1",
                    [&sess.id],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap()
        .1;
    assert_eq!(status, "completed_partial");
    let dash = f.learning.get_dashboard_snapshot(Some(&f.generation)).unwrap();
    assert_ne!(dash.resume.session_id.as_deref(), Some(sess.id.as_str()));
    let _ = qt;
}

#[test]
fn linked_game_cascades_invalidation_and_rejects_broken_ref() {
    let f = StudyFixture::new();
    // Reject broken question_ref (BUG-28)
    let broken = f.library.create_practice_entity(
        "gt-broken",
        Some(&f.generation),
        &f.topic,
        Some(&f.lesson),
        "Broken",
        &TemplatePayload::GT03 {
            question_ref: Some("nonexistent-id".into()),
            question: None,
            options: None,
            correct_id: None,
            explanation: None,
        },
    );
    assert!(broken.is_err());

    let qt_payload = TemplatePayload::QT01 {
        question: "Câu nguồn?".into(),
        options: vec![
            QaOption {
                id: "a".into(),
                text: "Một".into(),
            },
            QaOption {
                id: "b".into(),
                text: "Hai".into(),
            },
        ],
        correct_id: "a".into(),
        explanation: None,
    };
    let (qt, _) = f
        .library
        .create_practice_entity(
            "qt-link",
            Some(&f.generation),
            &f.topic,
            Some(&f.lesson),
            "Q link",
            &qt_payload,
        )
        .unwrap();
    let (gm, _) = f
        .library
        .create_practice_entity(
            "gm-link",
            Some(&f.generation),
            &f.topic,
            Some(&f.lesson),
            "G link",
            &TemplatePayload::GT03 {
                question_ref: Some(qt.id.clone()),
                question: None,
                options: None,
                correct_id: None,
                explanation: None,
            },
        )
        .unwrap();

    let (sess, _) = f
        .learning
        .start_or_resume_session(
            "gm-sess",
            Some(&f.generation),
            "chapter",
            Some(&f.topic),
            Some(&f.chapter),
            "game",
            "practice",
            Some("G-T03"),
            None,
            None,
        )
        .unwrap();
    assert!(sess.items.iter().any(|i| i.entity_id == gm.id));

    // Semantically editing referenced Q-T01 must cascade invalidation to G-T03 session item (BUG-27)
    let revised = TemplatePayload::QT01 {
        question: "Câu nguồn đã đổi?".into(),
        options: vec![
            QaOption {
                id: "a".into(),
                text: "Một".into(),
            },
            QaOption {
                id: "b".into(),
                text: "Hai".into(),
            },
        ],
        correct_id: "b".into(),
        explanation: None,
    };
    f.library
        .publish_content_revision("edit-qt-link", Some(&f.generation), &qt.id, "Q link", &revised)
        .unwrap();

    let phase: String = f
        .boot
        .db
        .with_read(Some(&f.generation), |db, _| {
            Ok(db
                .query_row(
                    "SELECT phase FROM session_items WHERE session_id = ?1 AND entity_id = ?2",
                    rusqlite::params![&sess.id, &gm.id],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap()
        .1;
    assert_eq!(phase, "invalidated");
}

#[test]
fn waiting_card_assist_skip_and_undo_cleanup_work_cleanly() {
    let f = StudyFixture::new();
    let sess = f.chapter_flashcards("wait-test");
    let item = sess.items.iter().find(|i| i.entity_id == f.card).unwrap();
    f.learning
        .reveal_flashcard("w-rev", Some(&f.generation), &sess.id, &item.id)
        .unwrap();
    // Grade Again (1) to schedule an intra-session waiting repeat
    let (after_again, _) = f
        .learning
        .grade_flashcard("w-again", Some(&f.generation), &sess.id, &item.id, 1)
        .unwrap();
    let repeat = after_again
        .items
        .iter()
        .find(|i| i.entity_id == f.card && i.phase == "waiting")
        .expect("waiting repeat must exist");

    // Make waiting repeat due now and verify mark_item_assisted succeeds (BUG-05)
    f.boot
        .db
        .lock_writer()
        .unwrap()
        .execute(
            "UPDATE session_items SET waiting_until = 1 WHERE id = ?1",
            [&repeat.id],
        )
        .unwrap();
    let (assisted, _) = f
        .learning
        .mark_item_assisted("w-assist", Some(&f.generation), &sess.id, &repeat.id)
        .unwrap();
    assert!(assisted);

    // Undo removes the waiting repeat row cleanly (BUG-26)
    let (after_undo, _) = f
        .learning
        .undo_flashcard_grade("w-undo", Some(&f.generation), &sess.id)
        .unwrap();
    assert!(!after_undo.items.iter().any(|i| i.id == repeat.id));
}

#[test]
fn chapter_credit_accepts_multiple_cosmetic_revisions_and_does_not_duplicate() {
    let f = StudyFixture::new();
    f.edit_card("cosmetic-before-session", None);
    let session = f.chapter_flashcards("credit-session");
    f.edit_card("cosmetic-during-session", None);
    for (idx,item) in session.items.iter().enumerate() {
        f.learning.reveal_flashcard(&format!("credit-reveal-{idx}"),Some(&f.generation),&session.id,&item.id).unwrap();
        f.learning.grade_flashcard(&format!("credit-grade-{idx}"),Some(&f.generation),&session.id,&item.id,3).unwrap();
    }
    for req in ["finish-credit","finish-credit-again"] {
        f.learning.finish_or_pause_session(req,Some(&f.generation),&session.id,true,0).unwrap();
    }
    let count:i64=f.boot.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM practice_credits WHERE session_id=?1 AND revoked_at IS NULL",[&session.id],|r|r.get(0)).unwrap();
    assert_eq!(count,1);
    // A previous app version completed this same compatible session but omitted its credit.
    f.boot.db.lock_writer().unwrap().execute("DELETE FROM practice_credits WHERE session_id=?1",[&session.id]).unwrap();
    f.learning.finish_or_pause_session("reconcile-existing-completion",Some(&f.generation),&session.id,true,0).unwrap();
    let count:i64=f.boot.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM practice_credits WHERE session_id=?1 AND revoked_at IS NULL",[&session.id],|r|r.get(0)).unwrap();assert_eq!(count,1);
}
