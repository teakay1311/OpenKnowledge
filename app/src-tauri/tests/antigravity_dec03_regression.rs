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
    for (ext, utf16) in [("docx", false), ("txt", false), ("txt", true)] {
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
        let body = "PostgreSQL lưu trữ dữ liệu bền vững trong các bảng cơ sở dữ liệu.";
        if ext == "docx" {
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            zip.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            write!(zip,r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{body}</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
            zip.finish().unwrap();
        } else if utf16 {
            let mut encoded = vec![0xff, 0xfe];
            encoded.extend(body.encode_utf16().flat_map(u16::to_le_bytes));
            fs::write(&path, encoded).unwrap();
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
        if ext == "txt" {
            let source_text = lib.render_source_page(None, requested, 1, 100.0, None).unwrap();
            assert_eq!(source_text.text_content.as_deref(), Some(body));
            assert!(detail.issues.iter().all(|issue| issue.kind != "source"));
        }
        let imp = ImportService::new(b.clone());
        let correct = imp
            .reprocess_document_with_options("valid-reprocess", None, &topic, Some(requested), None, true, false)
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
            .reprocess_document_with_options("reprocess", None, &topic, Some(requested), None, true, false)
            .unwrap()
            .0;
        assert!(
            proposals.is_empty(),
            "{ext} should not target the Markdown slide {old}"
        );
        let practice = imp.reprocess_document_with_options(
            "practice-reprocess", None, &topic, Some(requested), None, false, true,
        ).unwrap().0;
        let c = b.db.lock_writer().unwrap();
        for id in practice {
            let (kind, source): (String, String) = c.query_row(
                "SELECT e.kind, sr.source_version_id FROM review_issues i
                 JOIN entities e ON e.id = i.target_entity_id
                 JOIN content_revisions r ON r.id = i.target_revision_id
                 JOIN json_each(r.source_ref_ids_json) ref JOIN source_references sr ON sr.id = ref.value
                 WHERE i.id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?)),
            ).unwrap();
            assert!(matches!(kind.as_str(), "flashcard" | "question" | "game_content"));
            assert_eq!(&source, requested);
        }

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

#[test]
fn pop17_draft_sources_survive_legacy_upgrade_and_backup_without_changing_learning() {
    use knowledge_desktop_lib::app_services::library_service::EditorSourceSelection;
    use knowledge_desktop_lib::domain::types::SourceLocator;

    let dir = tempfile::tempdir().unwrap();
    let boot = boot(dir.path());
    let library = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());
    let settings = SettingsService::new(boot.clone(), Arc::new(LocalAiRuntime::new()));
    let path = dir.path().join("original.md");
    fs::write(&path, "# Chapter\n\n## Lesson\n\nSQLite stores data in a database file.\n").unwrap();
    let topic_id = import(&boot, path, "original", None);
    let source_path = dir.path().join("manual.md");
    fs::write(&source_path, "# Nguồn đính kèm\n").unwrap();
    let other_topic = import(&boot, source_path, "manual", None);
    let source = library.get_topic_detail(None, &other_topic).unwrap().sources[0].id.clone();
    let (_, blocks) = library.editor_source_blocks(None, &other_topic, &source).unwrap();
    let selection = EditorSourceSelection {
        source_version_id: source.clone(),
        locator: blocks[0].locator.clone(),
        quote: Some("Nguồn đính kèm".into()),
    };
    let topic = library.get_topic_detail(None, &topic_id).unwrap();
    let lesson = topic.entities.iter().find(|entity| entity.kind == "lesson").unwrap();
    let slides: Vec<_> = topic.entities.iter().filter(|entity| entity.kind == "slide").collect();
    let slide = slides[0];
    let slide_ids = slides.iter().map(|slide| slide.id.clone()).collect::<Vec<_>>();
    assert!(learning.complete_lesson("complete", None, &lesson.id, &slide_ids).unwrap().0);
    let revision = slide.current_revision_id.as_deref().unwrap();
    let payload = serde_json::from_value::<TemplatePayload>(slide.payload.clone()).unwrap();
    library.save_content_draft_checked("legacy", None, &slide.id, &payload, Some(revision)).unwrap();

    let published_refs = |revision_id: &str| -> Vec<String> {
        let db = boot.db.lock_writer().unwrap();
        let json: String = db.query_row("SELECT source_ref_ids_json FROM content_revisions WHERE id=?1",
            [revision_id], |row| row.get(0)).unwrap();
        serde_json::from_str(&json).unwrap()
    };
    let originals = published_refs(revision);
    let legacy_archive = dir.path().join("before-column.knowledgebackup");
    let current_archive = dir.path().join("before-rewrite.knowledgebackup");
    settings.start_backup(&current_archive, "manual", false).unwrap();
    make_legacy_draft_archive(&current_archive, &legacy_archive);
    settings.restore_backup_transition(&legacy_archive).unwrap();
    assert!(library.load_content_editor_draft(None, &slide.id, revision).unwrap().1.unwrap().source_refs.is_empty());

    let before = boot.db.current_meta().unwrap().data_revision;
    assert_eq!(library.save_content_draft_with_sources("foreign", None, &slide.id, &payload,
        Some(revision), &[selection.clone()]).unwrap_err().code, "SOURCE_NOT_FOUND");
    assert_eq!(boot.db.current_meta().unwrap().data_revision, before);
    {
        let db = boot.db.lock_writer().unwrap();
        db.execute("UPDATE topic_documents SET topic_id=?1 WHERE source_version_id=?2", params![topic_id, source]).unwrap();
        db.execute("INSERT INTO flashcard_schedules(card_id, recall_revision_id, state, stability, difficulty,
            due_at, last_review_at, reps, updated_at)
            SELECT id, current_revision_id, 'review', 5.0, 5.0, 100, 50, 3, 50 FROM entities
            WHERE topic_id=?1 AND kind='flashcard' LIMIT 1", [&topic_id]).unwrap();
    }
    let checks = [
        ("bad-block", EditorSourceSelection { locator: SourceLocator::TextBlock {
            block_id: "md-b999".into(), start_byte: 0, end_byte: 0 }, ..selection.clone() }),
        ("bad-offset", EditorSourceSelection { locator: SourceLocator::TextBlock {
            block_id: "md-b0".into(), start_byte: 5, end_byte: 6 }, ..selection.clone() }),
        ("bad-quote", EditorSourceSelection { quote: Some("wrong excerpt".into()), ..selection.clone() }),
    ];
    for (request, bad) in checks {
        assert_eq!(library.save_content_draft_with_sources(request, None, &slide.id, &payload,
            Some(revision), &[bad]).unwrap_err().code, "INVALID_LOCATOR");
    }
    assert_eq!(library.save_content_draft_with_sources("stale", None, &slide.id, &payload,
        Some("obsolete"), &[selection.clone()]).unwrap_err().code, "REVISION_CONFLICT");
    assert_eq!(boot.db.current_meta().unwrap().data_revision, before);
    assert_eq!(published_refs(revision), originals);

    library.save_content_draft_with_sources("attach", None, &slide.id, &payload, Some(revision),
        &[selection.clone(), selection.clone()]).unwrap();
    library.save_content_draft_checked("plain-save", None, &slide.id, &payload, Some(revision)).unwrap();
    let read_refs = || library.load_content_editor_draft(None, &slide.id, revision)
        .unwrap().1.unwrap().source_refs;
    assert_eq!(read_refs(), vec![selection.clone()]);
    assert_eq!(published_refs(revision), originals);

    let learning_rows = || {
        let db = boot.db.lock_writer().unwrap();
        db.query_row("SELECT
            (SELECT json_group_array(json_array(lesson_id, completed_revision_id)) FROM lesson_progress),
            (SELECT json_group_array(json_array(card_id, recall_revision_id, reps, due_at)) FROM flashcard_schedules),
            (SELECT COUNT(*) FROM review_events)", [], |row|
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?))).unwrap()
    };
    let before_learning = learning_rows();
    library.detach_source("detach", None, &topic_id, &source).unwrap();
    assert!(!library.render_source_page(None, &source, 1, 100.0, None).unwrap().is_missing);
    let archive = dir.path().join("draft-only.knowledgebackup");
    settings.start_backup(&archive, "manual", false).unwrap();
    settings.restore_backup_transition(&archive).unwrap();
    assert_eq!(read_refs(), vec![selection]);
    assert!(!library.render_source_page(None, &source, 1, 100.0, None).unwrap().is_missing);
    let (applied, _) = library.publish_content_revision_checked(
        "apply", None, &slide.id, &slide.title, &payload, Some(revision)).unwrap();
    let applied_refs = published_refs(applied.current_revision_id.as_deref().unwrap());
    assert!(applied_refs.starts_with(&originals));
    assert_eq!(applied_refs.len(), originals.len() + 1);
    assert_eq!(learning_rows(), before_learning);
    assert_eq!(published_refs(revision), originals);
    assert!(library.load_content_draft(None, &slide.id).unwrap().is_none());
}


fn make_legacy_draft_archive(source: &Path, destination: &Path) {
    use knowledge_desktop_lib::infra::backup::BackupManifest;
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let mut archive = zip::ZipArchive::new(fs::File::open(source).unwrap()).unwrap();
    let mut manifest: BackupManifest = serde_json::from_reader(archive.by_name("manifest.json").unwrap()).unwrap();
    let snapshot = tempfile::NamedTempFile::new().unwrap();
    let database_entry = "database/snapshot.sqlite";
    std::io::copy(&mut archive.by_name(database_entry).unwrap(), &mut snapshot.as_file()).unwrap();
    let db = rusqlite::Connection::open(snapshot.path()).unwrap();
    db.execute_batch("PRAGMA journal_mode=DELETE; ALTER TABLE content_drafts DROP COLUMN source_ref_ids_json").unwrap();
    drop(db);
    let database = fs::read(snapshot.path()).unwrap();
    let meta = manifest.entries.iter_mut().find(|entry| entry.relative_path == database_entry).unwrap();
    meta.size_bytes = database.len() as u64;
    meta.sha256 = hex::encode(Sha256::digest(&database));

    let mut output = zip::ZipWriter::new(fs::File::create(destination).unwrap());
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        output.start_file(entry.name(), zip::write::SimpleFileOptions::default()).unwrap();
        match entry.name() {
            "manifest.json" => serde_json::to_writer(&mut output, &manifest).unwrap(),
            "database/snapshot.sqlite" => output.write_all(&database).unwrap(),
            _ => {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).unwrap();
                output.write_all(&bytes).unwrap();
            }
        }
    }
    output.finish().unwrap();
}

#[test]
fn practice_reprocess_uses_current_source_links_and_rejects_stale_dependencies_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    let imp = ImportService::new(b.clone());
    let path = dir.path().join("terms.md");
    fs::write(&path, "# Chương 1. Thuật ngữ\n\n## Khái niệm\n\nPrompt là chỉ dẫn đầu vào giúp định hướng mô hình AI tạo kết quả chính xác.\n\nContext là thông tin nền giúp mô hình hiểu rõ phạm vi và yêu cầu nhiệm vụ.\n\nOutput là kết quả đầu ra được định dạng theo mong muốn của người dùng.\n").unwrap();
    let topic = import(&b, path, "link-import", None);
    let source = lib.get_topic_detail(None, &topic).unwrap().sources.remove(0).id;
    let reprocess = |request: &str| {
        imp.reprocess_document_with_options(request, None, &topic, Some(&source), None, false, true).unwrap().0
    };
    let read_game = |proposal_ids: &[String], template: &str| {
        let db = b.db.lock_writer().unwrap();
        db.query_row(
            "SELECT i.id, e.id, i.target_revision_id, i.proposed_payload_json
             FROM review_issues i JOIN entities e ON e.id=i.target_entity_id
             WHERE i.id IN (SELECT value FROM json_each(?1)) AND e.template_id=?2 ORDER BY e.id LIMIT 1",
            params![serde_json::to_string(proposal_ids).unwrap(), template],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
        ).unwrap()
    };
    // Reordering existing games must leave their source locator and base revision as the match keys.
    b.db.lock_writer().unwrap().execute(
        "UPDATE entities SET sort_order=-sort_order WHERE topic_id=?1 AND kind='game_content'", [&topic],
    ).unwrap();
    let ids = reprocess("links-only");
    let game3 = read_game(&ids, "G-T03");
    let game1 = read_game(&ids, "G-T01");
    let TemplatePayload::GT03 { question_ref: Some(question), .. } = serde_json::from_str(&game3.3).unwrap() else {
        panic!("reprocessed search game must reference a persisted question")
    };
    let TemplatePayload::GT01 { pairs, .. } = serde_json::from_str(&game1.3).unwrap() else {
        panic!("matching proposal expected")
    };
    let mut ku_ids: Vec<_> = pairs.into_iter().flat_map(|pair| pair.dependency_refs).collect();
    ku_ids.sort();
    assert!(ku_ids.len() >= 2);
    {
        let db = b.db.lock_writer().unwrap();
        let (kind, template, game_locator, question_locator, revision): (String, String, String, String, String) = db.query_row(
            "SELECT q.kind, q.template_id, gref.locator_json, qref.locator_json, g.current_revision_id
             FROM entities q JOIN content_revisions qr ON qr.id=q.current_revision_id
             JOIN source_references qref ON qref.id=json_extract(qr.source_ref_ids_json,'$[0]')
             JOIN entities g ON g.id=?2 JOIN content_revisions gr ON gr.id=g.current_revision_id
             JOIN source_references gref ON gref.id=json_extract(gr.source_ref_ids_json,'$[0]')
             WHERE q.id=?1 AND q.topic_id=g.topic_id AND qref.source_version_id=gref.source_version_id
               AND qref.source_version_id=?3",
            params![question, game3.1, source],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        ).unwrap();
        assert_eq!((kind.as_str(), template.as_str()), ("question", "Q-T01"));
        assert_eq!(game_locator, question_locator);
        assert_eq!(revision, game3.2);
        let kinds: i64 = db.query_row(
            "SELECT COUNT(*) FROM review_issues i JOIN entities e ON e.id=i.target_entity_id
             WHERE i.id IN (SELECT value FROM json_each(?1)) AND e.kind NOT IN ('question','game_content','flashcard')",
            [serde_json::to_string(&ids).unwrap()], |r| r.get(0),
        ).unwrap();
        assert_eq!(kinds, 0);
    }

    let mut question_payload: TemplatePayload = {
        let db = b.db.lock_writer().unwrap();
        let payload: String = db.query_row(
            "SELECT r.payload_json FROM entities e JOIN content_revisions r ON r.id=e.current_revision_id WHERE e.id=?1",
            [&question], |r| r.get(0),
        ).unwrap();
        serde_json::from_str(&payload).unwrap()
    };
    let TemplatePayload::QT01 { explanation, .. } = &mut question_payload else { panic!("Expected Q-T01") };
    *explanation = Some("Giải thích được trình bày lại.".into());
    lib.publish_content_revision("cosmetic-question", None, &question, "Trắc nghiệm", &question_payload).unwrap();
    lib.resolve_or_dismiss_issue("apply-matching", None, &game1.0, "apply").unwrap();
    lib.resolve_or_dismiss_issue("apply-find-answer", None, &game3.0, "apply").unwrap();
    let targets = |entity: &str, kind: &str| {
        let db = b.db.lock_writer().unwrap();
        let mut stmt = db.prepare(
            "SELECT d.target_entity_id, d.target_revision_id=target.current_revision_id
             FROM entities e JOIN content_dependencies d ON d.owner_revision_id=e.current_revision_id
             JOIN entities target ON target.id=d.target_entity_id
             WHERE e.id=?1 AND d.dep_kind=?2 AND target.topic_id=e.topic_id ORDER BY d.target_entity_id",
        ).unwrap();
        stmt.query_map(params![entity, kind], |r| {
            assert!(r.get::<_, bool>(1)?);
            r.get::<_, String>(0)
        }).unwrap().collect::<Result<Vec<_>, _>>().unwrap()
    };
    assert_eq!(targets(&game1.1, "ku"), ku_ids);
    assert_eq!(targets(&game3.1, "linked_item"), [question.clone()]);

    let learning = LearningService::new(b.clone());
    let refreshed = lib.get_topic_detail(None, &topic).unwrap();
    for lesson in refreshed.entities.iter().filter(|e| e.kind == "lesson") {
        let slides = refreshed.entities.iter()
            .filter(|e| e.kind == "slide" && e.parent_id.as_ref() == Some(&lesson.id))
            .map(|e| e.id.clone()).collect::<Vec<_>>();
        learning.complete_lesson(&format!("read-{}", lesson.id), None, &lesson.id, &slides).unwrap();
    }
    for chapter in refreshed.entities.iter().filter(|e| e.kind == "chapter") {
        learning.complete_chapter_summary(&format!("summary-{}", chapter.id), None, &chapter.id).unwrap();
    }
    let game_session = learning.start_or_resume_session(
        "post-apply-game", None, "topic", Some(&topic), None, "game", "practice", Some("G-T03"), None, None,
    ).unwrap().0;
    let game_item = game_session.items.iter().find(|item| item.entity_id == game3.1).unwrap();
    let refreshed_game = refreshed.entities.iter().find(|entity| entity.id == game3.1).unwrap();
    assert_eq!(Some(&game_item.revision_id), refreshed_game.current_revision_id.as_ref());
    assert!(game_item.public_payload["options"].as_array().is_some_and(|options| options.len() >= 2));

    let fresh = reprocess("again");
    let blocked = read_game(&fresh, "G-T03");
    let stale_ku = read_game(&fresh, "G-T01");
    // Seed a draft and change linked targets after proposal creation.
    lib.save_content_draft("save-game", None, &blocked.1, &serde_json::from_str(&blocked.3).unwrap()).unwrap();
    let snapshot = || {
        let db = b.db.lock_writer().unwrap();
        db.query_row(
            "SELECT json_array(
                (SELECT COUNT(*) FROM content_revisions),
                (SELECT COUNT(*) FROM content_dependencies),
                (SELECT COUNT(*) FROM content_drafts),
                (SELECT COUNT(*) FROM search_fts),
                (SELECT COUNT(*) FROM lesson_progress),
                (SELECT COUNT(*) FROM flashcard_schedules),
                (SELECT COUNT(*) FROM learning_sessions),
                (SELECT current_revision_id FROM entities WHERE id=?1),
                (SELECT current_revision_id FROM entities WHERE id=?2),
                (SELECT state FROM review_issues WHERE id=?3),
                (SELECT state FROM review_issues WHERE id=?4)
             )",
            params![blocked.1, stale_ku.1, blocked.0, stale_ku.0], |r| r.get::<_, String>(0),
        ).unwrap()
    };
    let TemplatePayload::QT01 { question: prompt, .. } = &mut question_payload else { panic!("Expected Q-T01") };
    *prompt = "Câu hỏi có nội dung mới?".into();
    lib.publish_content_revision("semantic-question", None, &question, "Trắc nghiệm", &question_payload).unwrap();
    let before = snapshot();
    let error = lib.resolve_or_dismiss_issue("apply-stale-question", None, &blocked.0, "apply").unwrap_err();
    assert_eq!(error.code, "STALE_PROPOSAL");
    assert_eq!(snapshot(), before);
    {
        let db = b.db.lock_writer().unwrap();
        db.execute("UPDATE entities SET status='suspended' WHERE id=?1", [&question]).unwrap();
        db.execute("UPDATE entities SET deleted_at=1 WHERE id=?1", [&ku_ids[0]]).unwrap();
    }
    let before = snapshot();
    for (request, proposal) in [("apply-blocked", &blocked.0), ("apply-stale-ku", &stale_ku.0)] {
        assert_eq!(lib.resolve_or_dismiss_issue(request, None, proposal, "apply").unwrap_err().code, "STALE_PROPOSAL");
        assert_eq!(snapshot(), before);
    }
}

#[test]
fn docx_review_context_uses_extracted_offsets_and_recovers_the_exact_legacy_source() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    let path = dir.path().join("grid.docx");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)).unwrap();
    let grid = "<w:gridCol w:w=\"2000\"/>".repeat(1025);
    let long = "Điện toán ".repeat(1024);
    write!(zip, r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:tbl><w:tblGrid>{grid}</w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>{long}</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>"#).unwrap();
    zip.finish().unwrap();
    let zip_size = fs::metadata(&path).unwrap().len();
    let topic = import(&b, path, "docx-grid", None);
    let detail = lib.get_topic_detail(None, &topic).unwrap();
    let source = &detail.sources[0];
    let issue = detail.issues.iter().find(|issue| issue.reason_code == "docx_table_grid_inconsistent").unwrap();
    let context = issue.source_context.as_ref().unwrap();
    assert_eq!(context.source_version_id, source.id);
    assert_eq!(context.format.as_deref(), Some("docx"));
    use knowledge_desktop_lib::domain::types::SourceLocator;
    let locator = context.locator.clone().unwrap();
    let SourceLocator::TextBlock { block_id, end_byte, .. } = &locator else { panic!("DOCX block expected") };
    assert_eq!(block_id, "docx-tbl-0");
    assert!(*end_byte as u64 > zip_size);
    use knowledge_desktop_lib::app_services::library_service::EditorSourceSelection;
    lib.validate_editor_source_selection(None, &topic, &EditorSourceSelection {
        source_version_id: source.id.clone(), locator: locator.clone(), quote: None,
    }).unwrap();
    assert!(lib.validate_editor_source_selection(None, &topic, &EditorSourceSelection {
        source_version_id: source.id.clone(),
        locator: SourceLocator::TextBlock { block_id: block_id.clone(), start_byte: 1, end_byte: 2 }, quote: None,
    }).is_err());
    b.db.lock_writer().unwrap().execute("UPDATE review_issues SET old_payload_json=NULL WHERE id=?1", [&issue.id]).unwrap();
    let legacy = lib.get_topic_detail(None, &topic).unwrap().issues.into_iter()
        .find(|candidate| candidate.id == issue.id).unwrap().source_context.unwrap();
    assert_eq!(legacy.source_version_id, source.id);
    assert_eq!(legacy.format.as_deref(), Some("docx"));
    assert!(legacy.locator.is_none());
}

#[test]
fn proposal_apply_validates_inherited_dependencies_and_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    let path = dir.path().join("dependency.md");
    fs::write(&path, "# Chương 1\n\n## Bài 1\n\nSQLite là cơ sở dữ liệu nhúng lưu trữ bảng và chỉ mục trong một tệp.\n").unwrap();
    let topic = import(&b, path, "dependency-import", None);
    let other_topic = lib.create_topic("other-topic", None, "Other", "", None).unwrap().0.id;
    let (entity, base, ku, ku_revision, payload): (String, String, String, String, String) = {
        let db = b.db.lock_writer().unwrap();
        db.query_row(
            "SELECT e.id, r.id, d.target_entity_id, d.target_revision_id, r.payload_json
             FROM entities e JOIN content_revisions r ON r.id=e.current_revision_id
             JOIN content_dependencies d ON d.owner_revision_id=r.id
             WHERE e.topic_id=?1 AND e.kind='slide' AND d.dep_kind='ku' LIMIT 1",
            [&topic], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
        ).unwrap()
    };
    let template: TemplatePayload = serde_json::from_str(&payload).unwrap();
    lib.save_content_draft("dependency-draft", None, &entity, &template).unwrap();
    {
        let db = b.db.lock_writer().unwrap();
        db.execute(
            "INSERT INTO review_issues (id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,proposed_payload_json,created_at,updated_at)
             VALUES ('dependency-proposal',?1,?2,?3,'proposal','reprocess_proposal','Proposal','Update',?4,0,0)",
            params![topic, entity, base, payload],
        ).unwrap();
    }
    let snapshot = || {
        let db = b.db.lock_writer().unwrap();
        db.query_row(
            "SELECT json_array(
               (SELECT json_array(current_revision_id, recall_revision_id, status) FROM entities WHERE id=?1),
               (SELECT COUNT(*) FROM content_revisions),
               (SELECT COUNT(*) FROM content_dependencies),
               (SELECT json_array(id,base_revision_id,payload_json,source_ref_ids_json) FROM content_drafts WHERE entity_id=?1),
               (SELECT source_ref_ids_json FROM content_revisions WHERE id=?2),
               (SELECT COUNT(*) FROM source_references),
               (SELECT COUNT(*) FROM search_fts),
               (SELECT COUNT(*) FROM lesson_progress),
               (SELECT COUNT(*) FROM flashcard_schedules),
               (SELECT COUNT(*) FROM learning_sessions),
               (SELECT state FROM review_issues WHERE id='dependency-proposal')
             )",
            params![entity, base], |r| r.get::<_, String>(0),
        ).unwrap()
    };
    for variant in ["suspended", "deleted", "different-topic", "stale-revision", "cycle"] {
        {
            let db = b.db.lock_writer().unwrap();
            db.execute("UPDATE entities SET status=?1,deleted_at=?2,topic_id=?3 WHERE id=?4",
                params![if variant == "suspended" { "suspended" } else { "valid" },
                    (variant=="deleted").then_some(1), if variant=="different-topic" { &other_topic } else { &topic }, ku],
            ).unwrap();
            db.execute("UPDATE content_dependencies SET target_revision_id=?1 WHERE owner_revision_id=?2 AND target_entity_id=?3",
                params![if variant=="stale-revision" { &base } else { &ku_revision }, base, ku],
            ).unwrap();
            if variant=="cycle" {
                db.execute("INSERT INTO content_dependencies VALUES (?1,?2,?3,'ku')", params![ku_revision,entity,base]).unwrap();
            }
        }
        let before = snapshot();
        let error = lib.resolve_or_dismiss_issue(&format!("reject-{variant}"), None, "dependency-proposal", "apply").unwrap_err();
        assert_eq!(error.code, "STALE_PROPOSAL", "{variant}");
        assert_eq!(snapshot(), before, "{variant}");
    }
    {
        let db = b.db.lock_writer().unwrap();
        db.execute("DELETE FROM content_dependencies WHERE owner_revision_id=?1 AND target_entity_id=?2", params![ku_revision,entity]).unwrap();
        db.execute("INSERT INTO content_revisions (id,entity_id,base_revision_id,origin,revision_class,title,payload_json,payload_hash,semantic_hash,source_ref_ids_json,created_at)
                    SELECT 'ku-cosmetic',entity_id,id,origin,'cosmetic',title,payload_json,payload_hash,semantic_hash,source_ref_ids_json,1 FROM content_revisions WHERE id=?1", [&ku_revision]).unwrap();
        db.execute("UPDATE entities SET current_revision_id='ku-cosmetic',recall_revision_id=?1 WHERE id=?2", params![ku_revision,ku]).unwrap();
    }
    lib.resolve_or_dismiss_issue("compatible-recall", None, "dependency-proposal", "apply").unwrap();
    let detail = lib.get_topic_detail(None, &topic).unwrap();
    let published = detail.entities.iter().find(|e| e.id == entity).unwrap();
    assert_ne!(published.current_revision_id.as_deref(), Some(base.as_str()));
    let db = b.db.lock_writer().unwrap();
    let linked: (String, String, bool) = db.query_row(
        "SELECT d.target_entity_id,d.target_revision_id,r.source_ref_ids_json=old.source_ref_ids_json
         FROM content_revisions r JOIN content_dependencies d ON d.owner_revision_id=r.id
         JOIN content_revisions old ON old.id=r.base_revision_id
         WHERE r.id=?1 AND d.target_entity_id=?2",
        params![published.current_revision_id,ku], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
    ).unwrap();
    assert_eq!(linked, (ku, ku_revision, true));
}

#[test]
fn reprocess_ignores_ambiguous_practice_updates_but_resolves_their_game_links() {
    let dir = tempfile::tempdir().unwrap();
    let b = boot(dir.path());
    let lib = LibraryService::new(b.clone());
    let imp = ImportService::new(b.clone());
    let path = dir.path().join("multi-reference.md");
    fs::write(&path, "# Chương 1. Thuật ngữ\n\n## Khái niệm\n\nPrompt là chỉ dẫn đầu vào giúp định hướng mô hình AI tạo kết quả chính xác.\n\nContext là thông tin nền giúp mô hình hiểu rõ phạm vi và yêu cầu nhiệm vụ.\n\nOutput là kết quả đầu ra được định dạng theo mong muốn của người dùng.\n").unwrap();
    let topic = import(&b, path, "multi-ref-import", None);
    let source = lib.get_topic_detail(None, &topic).unwrap().sources.remove(0).id;
    let (first, second, control) = {
        let db = b.db.lock_writer().unwrap();
        let mut stmt = db.prepare(
            "SELECT e.id,r.id,r.source_ref_ids_json FROM entities e JOIN content_revisions r ON r.id=e.current_revision_id
             WHERE e.topic_id=?1 AND e.template_id='Q-T01' ORDER BY e.sort_order,e.id"
        ).unwrap();
        let ids = stmt.query_map([&topic], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?)))
            .unwrap().collect::<Result<Vec<_>,_>>().unwrap();
        assert!(ids.len() >= 3);
        (ids[0].clone(), ids[1].clone(), ids[2].clone())
    };
    let mut references: Vec<String> = serde_json::from_str(&first.2).unwrap();
    references.extend(serde_json::from_str::<Vec<String>>(&second.2).unwrap());
    for reverse in [false, true] {
        let revision = format!("multi-{reverse}");
        if reverse { references.reverse(); }
        {
            let db = b.db.lock_writer().unwrap();
            db.execute(
                "INSERT INTO content_revisions (id,entity_id,base_revision_id,origin,revision_class,title,payload_json,payload_hash,semantic_hash,source_ref_ids_json,created_at)
                 SELECT ?1,entity_id,id,origin,revision_class,title,payload_json,payload_hash,semantic_hash,?2,0
                 FROM content_revisions WHERE id=?3",
                params![revision, serde_json::to_string(&references).unwrap(), first.1],
            ).unwrap();
            db.execute("UPDATE entities SET current_revision_id=?1,recall_revision_id=?1 WHERE id=?2", params![revision,first.0]).unwrap();
            db.execute("UPDATE entities SET deleted_at=1 WHERE id=?1", [&second.0]).unwrap();
        }
        let ids = imp.reprocess_document_with_options(&format!("practice-{reverse}"),None,&topic,Some(&source),None,false,true).unwrap().0;
        let db = b.db.lock_writer().unwrap();
        let (ambiguous, unique, game, slides): (i64,i64,i64,i64) = db.query_row(
            "SELECT
               COUNT(*) FILTER (WHERE e.id=?2),
               COUNT(*) FILTER (WHERE e.id=?3 AND i.target_revision_id=?4),
               COUNT(*) FILTER (WHERE e.template_id='G-T03' AND json_extract(i.proposed_payload_json,'$.question_ref')=?2),
               COUNT(*) FILTER (WHERE e.kind='slide')
             FROM review_issues i JOIN entities e ON e.id=i.target_entity_id
             WHERE i.id IN (SELECT value FROM json_each(?1))",
            params![serde_json::to_string(&ids).unwrap(),first.0,control.0,control.1],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)),
        ).unwrap();
        assert_eq!((ambiguous, unique, game, slides), (0, 1, 2, 0));
        let actual: String = db.query_row("SELECT current_revision_id FROM entities WHERE id=?1",[&first.0],|r|r.get(0)).unwrap();
        assert_eq!(actual, revision);
    }
}
