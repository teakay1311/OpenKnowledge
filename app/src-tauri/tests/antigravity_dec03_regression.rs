use knowledge_desktop_lib::{
    app_services::{
        bootstrap::AppBootstrap,
        import_service::{ImportService, StartImportPayload},
        learning_service::LearningService,
        library_service::LibraryService,
        settings_service::SettingsService,
    },
    domain::types::{TemplatePayload, SYSTEM_UNCLASSIFIED_FOLDER_ID},
    infra::{ai::runtime::LocalAiRuntime, extractors::markdown::extract_markdown_str},
};
use rusqlite::{ffi, params};
use std::{
    ffi::c_void,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

fn boot(dir: &Path) -> Arc<AppBootstrap> {
    Arc::new(AppBootstrap::start(&dir.join("data"), &dir.join("cache")).unwrap())
}

fn import(
    boot: &Arc<AppBootstrap>,
    path: PathBuf,
    request_id: &str,
    target: Option<&str>,
) -> String {
    let imp = ImportService::new(boot.clone());
    let handle = imp.register_native_paths(&[path]).remove(0);
    let batch = imp
        .start_import(
            request_id,
            None,
            &StartImportPayload {
                handle_ids: vec![handle.handle_id],
                target_mode: if target.is_some() {
                    "existing"
                } else {
                    "separate"
                }
                .into(),
                target_topic_id: target.map(str::to_string),
                target_folder_id: None,
                group_title: None,
            },
        )
        .unwrap()
        .0;
    let job = imp.process_job(&batch.job_ids[0]).unwrap().0;
    assert!(
        matches!(job.state.as_str(), "completed" | "partial"),
        "{job:?}"
    );
    job.published_topic_ids[0].clone()
}

#[test]
fn markdown_table_limit_does_not_leak_marker_into_lists() {
    let table = format!(
        "|{}\n  |{}\n  |{}\n",
        "h|".repeat(1025),
        "-|".repeat(1025),
        "v|".repeat(1025)
    );
    let samples = [
        format!("- Before\n- {table}\n- After\n"),
        format!("- Before\n\n- {table}\n\n- After\n"),
        format!("- Before\n\n  {table}\n\n- After\n"),
    ];

    for (i, raw) in samples.iter().enumerate() {
        let out = extract_markdown_str(raw, "list.md").unwrap();
        let items: Vec<_> = out.blocks.iter().flat_map(|b| &b.list_items).collect();
        let issues: Vec<_> = out
            .blocks
            .iter()
            .filter_map(|b| b.unresolved_reason.as_deref())
            .collect();
        println!("P1-05 sample={i} items={items:?} issues={issues:?}");
        assert_eq!(
            items.iter().map(|value| value.as_str()).collect::<Vec<_>>(),
            ["Before", "After"]
        );
        assert_eq!(issues, ["markdown_table_limit"]);
    }
}

#[test]
fn duplicate_preserves_blockers_and_apply_rejects_reports() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let topic = lib
        .create_topic("topic", None, "Report", "", None)
        .unwrap()
        .0;
    let payload: TemplatePayload = serde_json::from_value(
        serde_json::json!({"template_id":"F-T02","term":"Alpha","definition":"Beta"}),
    )
    .unwrap();
    let card = lib
        .create_practice_entity("card", None, &topic.id, None, "Card", &payload)
        .unwrap()
        .0;
    let issue = learn
        .report_content_issue(
            "report",
            None,
            &card.id,
            "answer_wrong",
            "Wrong answer",
            None,
            None,
            false,
        )
        .unwrap()
        .0;
    let before = lib.get_topic_detail(None, &topic.id).unwrap();
    assert_eq!(
        before
            .entities
            .iter()
            .find(|e| e.id == card.id)
            .unwrap()
            .status,
        "suspended"
    );
    let clone = lib
        .duplicate_topic("clone", None, &topic.id, Some("Clone"), None)
        .unwrap()
        .0;
    assert_eq!(clone.issues.len(), 1);
    let clone_issue = &clone.issues[0];
    assert_ne!(clone_issue.id, issue);
    let clone_card = clone
        .entities
        .iter()
        .find(|e| e.kind == "flashcard")
        .unwrap();
    assert_eq!(clone_card.status, "suspended");
    assert_eq!(
        clone_issue.target_entity_id.as_deref(),
        Some(clone_card.id.as_str())
    );
    let error = lib
        .resolve_or_dismiss_issue("apply", None, &issue, "apply")
        .unwrap_err();
    assert_eq!(error.code, "INVALID_INPUT");
    assert!(
        lib.resolve_or_dismiss_issue("resolve-copy", None, &clone_issue.id, "resolve")
            .unwrap()
            .0
    );
    let after = lib.get_topic_detail(None, &topic.id).unwrap();
    assert_eq!(
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(after).unwrap()
    );
    let after_copy = lib.get_topic_detail(None, &clone.id).unwrap();
    assert_eq!(
        after_copy
            .entities
            .iter()
            .find(|e| e.id == clone_card.id)
            .unwrap()
            .status,
        "valid"
    );
    assert!(after_copy.issues.is_empty());
}

#[test]
fn duplicated_game_keeps_blocking_chain_and_recovers_with_its_own_question() {
    let dir = tempfile::tempdir().unwrap();
    let boot = boot(dir.path());
    let library = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot);
    let topic = library
        .create_topic("topic", None, "Chain", "", None)
        .unwrap()
        .0;
    let question_payload = serde_json::from_value(serde_json::json!({
        "template_id": "Q-T01", "question": "Q", "options": [{"id":"a","text":"A"},{"id":"b","text":"B"}], "correct_id": "a"
    })).unwrap();
    let question = library
        .create_practice_entity(
            "question",
            None,
            &topic.id,
            None,
            "Question",
            &question_payload,
        )
        .unwrap()
        .0;
    let game_payload = serde_json::from_value(
        serde_json::json!({"template_id":"G-T03","question_ref":question.id}),
    )
    .unwrap();
    let game = library
        .create_practice_entity("game", None, &topic.id, None, "Game", &game_payload)
        .unwrap()
        .0;
    let game_issue = learning
        .report_content_issue(
            "report-game",
            None,
            &game.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap()
        .0;
    learning
        .report_content_issue(
            "report-question",
            None,
            &question.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    library
        .resolve_or_dismiss_issue("dismiss-game", None, &game_issue, "dismiss")
        .unwrap();

    let cloned = library
        .duplicate_topic("clone", None, &topic.id, Some("Clone"), None)
        .unwrap()
        .0;
    let cloned_game = cloned
        .entities
        .iter()
        .find(|entity| entity.kind == "game_content")
        .unwrap();
    let cloned_question = cloned
        .entities
        .iter()
        .find(|entity| entity.kind == "question")
        .unwrap();
    assert_eq!(cloned_game.status, "suspended");
    assert_eq!(cloned_question.status, "suspended");
    assert_eq!(cloned.issues.len(), 1);
    assert_eq!(
        cloned.issues[0].target_entity_id.as_deref(),
        Some(cloned_question.id.as_str())
    );
    library
        .resolve_or_dismiss_issue(
            "dismiss-clone-question",
            None,
            &cloned.issues[0].id,
            "dismiss",
        )
        .unwrap();

    let restored = library.get_topic_detail(None, &cloned.id).unwrap();
    assert_eq!(
        restored
            .entities
            .iter()
            .find(|entity| entity.id == cloned_game.id)
            .unwrap()
            .status,
        "valid"
    );
    assert_eq!(
        restored
            .entities
            .iter()
            .find(|entity| entity.id == cloned_question.id)
            .unwrap()
            .status,
        "valid"
    );
    let original = library.get_topic_detail(None, &topic.id).unwrap();
    assert_eq!(
        original
            .entities
            .iter()
            .find(|entity| entity.id == game.id)
            .unwrap()
            .status,
        "suspended"
    );
    assert_eq!(
        original
            .entities
            .iter()
            .find(|entity| entity.id == question.id)
            .unwrap()
            .status,
        "suspended"
    );
}

#[test]
fn docx_and_plain_text_proposals_stay_with_the_selected_source() {
    for ext in ["docx", "txt"] {
        let dir = tempfile::tempdir().unwrap();
        let b = boot(dir.path());
        let lib = LibraryService::new(b.clone());
        let original = dir.path().join("original.md");
        fs::write(
            &original,
            "# Chapter\n\n## Lesson\n\nSQLite stores information in a database file.\n",
        )
        .unwrap();
        let topic = import(&b, original, "original", None);
        let path = dir.path().join(format!("second.{ext}"));
        let body = "PostgreSQL stores durable information in database tables.";
        if ext == "docx" {
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            zip.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            write!(zip,r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{body}</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
            zip.finish().unwrap();
        } else {
            fs::write(&path, body).unwrap();
        }
        import(&b, path, "second", Some(&topic));
        let detail = lib.get_topic_detail(None, &topic).unwrap();
        let old = &detail
            .sources
            .iter()
            .find(|s| s.format == "markdown")
            .unwrap()
            .id;
        let requested = &detail.sources.iter().find(|s| s.id != *old).unwrap().id;
        let imp = ImportService::new(b.clone());
        let correct = imp
            .reprocess_document("valid-reprocess", None, &topic, Some(requested))
            .unwrap()
            .0;
        assert!(
            !correct.is_empty(),
            "{ext} must preserve valid same-source updates"
        );
        {
            let c = b.db.lock_writer().unwrap();
            let target: String=c.query_row("SELECT sr.source_version_id FROM review_issues i
                JOIN content_revisions r ON r.id=i.target_revision_id
                JOIN json_each(r.source_ref_ids_json) ref JOIN source_references sr ON sr.id=ref.value
                WHERE i.id=?1", [&correct[0]], |r| r.get(0)).unwrap();
            assert_eq!(&target, requested);
            c.execute(
                "UPDATE entities SET deleted_at=1 WHERE kind='slide' AND current_revision_id IN (
                SELECT r.id FROM content_revisions r JOIN json_each(r.source_ref_ids_json) jr
                JOIN source_references s ON s.id=jr.value WHERE s.source_version_id=?1)",
                [requested],
            )
            .unwrap();
        }
        let proposals = ImportService::new(b.clone())
            .reprocess_document("reprocess", None, &topic, Some(requested))
            .unwrap()
            .0;
        assert!(
            proposals.is_empty(),
            "{ext} should not target the Markdown slide {old}"
        );
    }
}

#[test]
fn ag07_and_ag08_compare_checked_and_unchecked_writes() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    let payload: TemplatePayload = serde_json::from_value(
        serde_json::json!({"template_id":"F-T02","term":"Alpha","definition":"Beta"}),
    )
    .unwrap();
    let t = lib
        .create_topic("topic", None, "Before", "", None)
        .unwrap()
        .0;
    let card = lib
        .create_practice_entity("card", None, &t.id, None, "Original", &payload)
        .unwrap()
        .0;
    lib.publish_content_revision_checked(
        "rev-1",
        None,
        &card.id,
        "Newer",
        &payload,
        card.current_revision_id.as_deref(),
    )
    .unwrap();
    let stale = lib
        .publish_content_revision_checked(
            "rev-2",
            None,
            &card.id,
            "Stale",
            &payload,
            card.current_revision_id.as_deref(),
        )
        .unwrap_err();
    assert_eq!(stale.code, "REVISION_CONFLICT");
    assert_eq!(
        lib.publish_content_revision("rev-3", None, &card.id, "Stale", &payload)
            .unwrap()
            .0
            .title,
        "Stale"
    );
    let f = lib.create_folder("f", None, "Before").unwrap().0;
    lib.rename_folder("f-1", None, &f.id, "Newer", Some(f.metadata_rev))
        .unwrap();
    assert_eq!(
        lib.rename_folder("f-2", None, &f.id, "Stale", Some(f.metadata_rev))
            .unwrap_err()
            .code,
        "REVISION_CONFLICT"
    );
    assert_eq!(
        lib.rename_folder("f-3", None, &f.id, "Stale", None)
            .unwrap()
            .0
            .name,
        "Stale"
    );
    lib.update_topic_metadata("t-1", None, &t.id, "Newer", "", Some(t.metadata_rev))
        .unwrap();
    let stale = lib
        .update_topic_metadata("t-2", None, &t.id, "Stale", "", Some(t.metadata_rev))
        .unwrap_err();
    assert_eq!(stale.code, "REVISION_CONFLICT");
    assert_eq!(
        lib.update_topic_metadata("t-3", None, &t.id, "Stale", "", None)
            .unwrap()
            .0
            .title,
        "Stale"
    );
    let system = lib
        .rename_folder(
            "system",
            None,
            SYSTEM_UNCLASSIFIED_FOLDER_ID,
            "Blocked",
            None,
        )
        .unwrap_err();
    assert_eq!(system.code, "SYSTEM_FOLDER_PROTECTED");
    println!("P2-07/08 explicit revision returns REVISION_CONFLICT; absent revision commits stale content, folder and topic");
    println!("P1-06 rename protected folder returns {}", system.code);
}

#[test]
fn detach_returns_the_committed_availability_event_once() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let f = dir.path().join("source.md");
    fs::write(
        &f,
        "# Chapter\n\n## Lesson\n\nSQLite stores durable data on disk.",
    )
    .unwrap();
    let t = import(&b, f, "source", None);
    let lib = LibraryService::new(b.clone());
    let source = lib.get_topic_detail(None, &t).unwrap().sources[0]
        .id
        .clone();
    // Current content keeps blobs alive. Remove the QA references to isolate an otherwise unused attached source.
    b.db.lock_writer()
        .unwrap()
        .execute("UPDATE entities SET deleted_at=1 WHERE topic_id=?1", [&t])
        .unwrap();
    let snapshot = b.db.current_meta().unwrap();
    let (ok, events) = lib.detach_source("detach", None, &t, &source).unwrap();
    let end = b.db.current_meta().unwrap();
    let c = b.db.lock_writer().unwrap();
    let seqs: Vec<(i64, String)> = {
        let mut s=c.prepare("SELECT sequence,payload_json FROM event_outbox WHERE sequence>?1 ORDER BY sequence").unwrap();
        s.query_map([snapshot.event_sequence], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert!(ok && end.data_revision > snapshot.data_revision);
    println!(
        "P2-11 returned={:?}; recorded={seqs:?}",
        events.iter().map(|e| e.sequence).collect::<Vec<_>>()
    );
    let seq = seqs
        .iter()
        .find(|(_, p)| p.contains("source_availability_changed"))
        .unwrap()
        .0;
    assert!(events.iter().any(|e| e.sequence == seq));
    drop(c);
    assert!(lib
        .detach_source("detach", None, &t, &source)
        .unwrap()
        .1
        .is_empty());
}

#[test]
fn ag15_dashboard_query_growth_and_library_payload() {
    static SQL: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn trace(_: u32, _: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
        SQL.fetch_add(1, Ordering::Relaxed);
        0
    }
    let mut counts = Vec::new();
    for n in [1, 10, 30] {
        let dir = tempfile::tempdir().unwrap();
        let b = boot(dir.path());
        {
            let mut c = b.db.lock_writer().unwrap();
            let tx = c.transaction().unwrap();
            for i in 0..n {
                let t = format!("topic-{i}");
                let ch = format!("chapter-{i}");
                tx.execute("INSERT INTO topics(id,folder_id,title,normalized_name,kind,created_at,updated_at) VALUES (?1,?2,?1,?1,'structured',1,1)",
                    params![t,SYSTEM_UNCLASSIFIED_FOLDER_ID]).unwrap();
                tx.execute("INSERT INTO entities(id,topic_id,kind,created_at,updated_at) VALUES (?1,?2,'chapter',1,1)",params![ch,t]).unwrap();
            }
            tx.commit().unwrap();
            unsafe {
                ffi::sqlite3_trace_v2(
                    c.handle(),
                    ffi::SQLITE_TRACE_STMT as u32,
                    Some(trace),
                    std::ptr::null_mut(),
                );
            }
        }
        SQL.store(0, Ordering::Relaxed);
        LearningService::new(b.clone())
            .get_dashboard_snapshot(None)
            .unwrap();
        let dashboard = SQL.load(Ordering::Relaxed);
        SQL.store(0, Ordering::Relaxed);
        let library = LibraryService::new(b.clone())
            .get_library_snapshot(None, None, None)
            .unwrap();
        let library_sql = SQL.load(Ordering::Relaxed);
        assert_eq!(library.iter().map(|t| t.entities.len()).sum::<usize>(), n);
        assert!(library_sql <= 10);
        let bytes = serde_json::to_vec(&library).unwrap().len();
        println!("P2-15 topics={n} dashboard_sql={dashboard} library_sql={library_sql} library_json_bytes={bytes} entities={n}");
        counts.push(dashboard);
    }
    assert!(
        counts[2] <= 108,
        "Dashboard exceeded the 30% reduction target: {counts:?}"
    );
}

#[test]
fn ag13_double_undo_real_session() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    let l = LearningService::new(b.clone());
    let t = lib
        .create_topic("topic", None, "Cards", "", None)
        .unwrap()
        .0;
    for term in ["Alpha", "Beta", "Gamma"] {
        let p:TemplatePayload=serde_json::from_value(serde_json::json!({"template_id":"F-T02","term":term,"definition":format!("{term} definition")})).unwrap();
        lib.create_practice_entity(term, None, &t.id, None, term, &p)
            .unwrap();
    }
    let s = l
        .start_or_resume_session(
            "start",
            None,
            "topic",
            Some(&t.id),
            None,
            "flashcard",
            "new",
            None,
            None,
            None,
        )
        .unwrap()
        .0;
    let a = &s.items[0].id;
    let b = &s.items[1].id;
    l.reveal_flashcard("reveal-a", None, &s.id, a).unwrap();
    l.grade_flashcard("grade-a", None, &s.id, a, 3).unwrap();
    l.reveal_flashcard("reveal-b", None, &s.id, b).unwrap();
    l.grade_flashcard("grade-b", None, &s.id, b, 3).unwrap();
    l.undo_flashcard_grade("undo-b", None, &s.id).unwrap();
    let undone = l.undo_flashcard_grade("undo-a", None, &s.id).unwrap().0;
    assert_eq!(undone.items[undone.cursor_index as usize].id, *a);
    assert_eq!(undone.items[1].phase, "back");
    let graded = l.grade_flashcard("regrade-a", None, &s.id, a, 3).unwrap().0;
    assert_eq!(graded.items[graded.cursor_index as usize].id, *b);
    assert_eq!(graded.items[graded.cursor_index as usize].phase, "back");
    println!("P2-13 double Undo succeeded; grading A advances to B with backend phase=back");
    if let Ok(path) = std::env::var("QA_FLASHCARD_DTO") {
        fs::write(
            path,
            serde_json::to_vec(&serde_json::json!({"undone":undone,"graded":graded})).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn catalogue_retains_metadata_and_omits_unopened_content() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    for index in 0..30 {
        let file = dir.path().join(format!("chapter-{index}.md"));
        fs::write(
            &file,
            format!(
                "# Chapter {index}\n\n## Lesson\n\nA unique document {index} stores data. {}\n",
                "Long source text supports this QA lesson. ".repeat(120)
            ),
        )
        .unwrap();
        import(&b, file, &format!("import-{index}"), None);
    }
    let full = lib.get_library_snapshot(None, None, None).unwrap();
    let (_, compact) = lib
        .get_library_catalogue_versioned(None, None, None, Some(&[]))
        .unwrap();
    assert_eq!(full.len(), 30);
    assert_eq!(full.len(), compact.len());
    for (full, compact) in full.iter().zip(&compact) {
        assert_eq!(
            (
                &full.id,
                &full.title,
                &full.readiness,
                full.open_issue_count
            ),
            (
                &compact.id,
                &compact.title,
                &compact.readiness,
                compact.open_issue_count
            )
        );
        assert_eq!(full.entities.len(), compact.entities.len());
        if compact.catalogue_only {
            for slide in compact.entities.iter().filter(|node| node.kind == "slide") {
                assert_eq!(slide.payload, serde_json::json!({}));
            }
        }
    }
    let full_size = serde_json::to_vec(&full).unwrap().len();
    let compact_size = serde_json::to_vec(&compact).unwrap().len();
    assert!(
        compact_size * 10 <= full_size * 7,
        "{full_size} -> {compact_size}"
    );
    let unopened = compact.iter().find(|p| p.catalogue_only).unwrap();
    let opened = lib.get_topic_detail(None, &unopened.id).unwrap();
    assert!(opened
        .entities
        .iter()
        .any(|e| e.kind == "slide" && e.payload != serde_json::json!({})));
    println!("P2-15 catalogue 30 topics: {full_size} -> {compact_size} JSON bytes and full details still available");
}

#[test]
fn backup_round_trip_preserves_source_draft_review_and_lesson_links() {
    let dir = tempfile::tempdir().unwrap();
    let boot = boot(dir.path());
    let library = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());
    let settings = SettingsService::new(boot.clone(), Arc::new(LocalAiRuntime::new()));
    let path = dir.path().join("fixture.md");
    let text = "SQLite stores data in a database file.";
    fs::write(&path, format!("# Chapter\n\n## Lesson\n\n{text}\n")).unwrap();
    let topic_id = import(&boot, path, "import", None);
    let topic = library.get_topic_detail(None, &topic_id).unwrap();
    let source = &topic.sources[0].id;
    let lesson = topic
        .entities
        .iter()
        .find(|entity| entity.kind == "lesson")
        .unwrap();
    let slides = topic
        .entities
        .iter()
        .filter(|entity| {
            entity.kind == "slide" && entity.parent_id.as_deref() == Some(lesson.id.as_str())
        })
        .map(|entity| entity.id.clone())
        .collect::<Vec<_>>();
    assert!(!slides.is_empty());
    assert!(
        learning
            .complete_lesson("complete", None, &lesson.id, &slides)
            .unwrap()
            .0
    );
    let published = serde_json::from_value(
        serde_json::json!({"template_id":"F-T02","term":"Database","definition":"Persistent data"}),
    )
    .unwrap();
    let card = library
        .create_practice_entity(
            "card",
            None,
            &topic_id,
            Some(&lesson.id),
            "Card",
            &published,
        )
        .unwrap()
        .0;
    let draft = serde_json::from_value(serde_json::json!({"template_id":"F-T02","term":"Database","definition":"Structured persistent data"})).unwrap();
    library
        .save_content_draft_checked(
            "draft",
            None,
            &card.id,
            &draft,
            card.current_revision_id.as_deref(),
        )
        .unwrap();
    let report = learning
        .report_content_issue(
            "report",
            None,
            &card.id,
            "answer_wrong",
            "QA report",
            None,
            None,
            false,
        )
        .unwrap()
        .0;
    let before = library.get_topic_detail(None, &topic_id).unwrap();
    let references = library
        .render_source_page(None, source, 1, 100.0, None)
        .unwrap();
    assert!(references
        .text_content
        .as_deref()
        .is_some_and(|value| value.contains(text)));
    assert!(before
        .entities
        .iter()
        .any(|entity| entity.id == lesson.id && entity.completed));
    assert!(before.issues.iter().any(|issue| issue.id == report));

    let archive = dir.path().join("linked.knowledgebackup");
    settings.start_backup(&archive, "manual", false).unwrap();
    let old_generation = boot.db.current_meta().unwrap().generation_id;
    let (_, meta, _) = settings.restore_backup_transition(&archive).unwrap();
    let new_generation = meta.generation_id;
    assert_ne!(old_generation, new_generation);
    let after = library
        .get_topic_detail(Some(&new_generation), &topic_id)
        .unwrap();
    assert_eq!(
        serde_json::to_value(after).unwrap(),
        serde_json::to_value(before).unwrap()
    );
    let restored_source = library
        .render_source_page(Some(&new_generation), source, 1, 100.0, None)
        .unwrap();
    assert_eq!(restored_source.text_content, references.text_content);
    let restored_draft = library
        .load_content_draft(Some(&new_generation), &card.id)
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(restored_draft).unwrap(),
        serde_json::to_value(draft).unwrap()
    );
}
