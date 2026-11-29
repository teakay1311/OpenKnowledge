use knowledge_desktop_lib::app_services::bootstrap::AppBootstrap;
use knowledge_desktop_lib::app_services::import_service::{ImportService, StartImportPayload};
use knowledge_desktop_lib::app_services::learning_service::{LearningService, SeenSlideRevision};
use knowledge_desktop_lib::app_services::library_service::LibraryService;
use knowledge_desktop_lib::domain::types::SYSTEM_UNCLASSIFIED_FOLDER_ID;
use knowledge_desktop_lib::infra::extractors::json_pkg::parse_knowledge_package_file;
use std::{fs, path::Path, sync::Arc};
use tempfile::tempdir;

fn import_one(boot: &Arc<AppBootstrap>, request: &str, path: &Path) -> String {
    let import = ImportService::new(boot.clone());
    let handles = import.register_native_paths(&[path.to_path_buf()]);
    let result = import
        .start_import(
            request,
            None,
            &StartImportPayload {
                handle_ids: vec![handles[0].handle_id.clone()],
                target_mode: "separate".into(),
                target_folder_id: Some(SYSTEM_UNCLASSIFIED_FOLDER_ID.into()),
                target_topic_id: None,
                group_title: None,
            },
        )
        .unwrap();
    let job = import.process_job(&result.0.job_ids[0]).unwrap().0;
    assert_eq!(job.state, "completed");
    job.published_topic_ids[0].clone()
}

#[test]
fn portable_import_keeps_blob_and_reference_availability_consistent() {
    let dir = tempdir().unwrap();
    let boot = Arc::new(
        AppBootstrap::start(&dir.path().join("first"), &dir.path().join("cache1")).unwrap(),
    );
    let lib = LibraryService::new(boot.clone());
    let md = dir.path().join("original.md");
    fs::write(&md, "# Chương A\n## Bài A1\nThuật toán là tập hợp hữu hạn các bước xác định để giải quyết một bài toán cụ thể.\n").unwrap();
    let topic = import_one(&boot, "md-first", &md);
    let transfer = dir.path().join("transfer.json");
    lib.export_knowledge_json(None, &[topic], &transfer)
        .unwrap();
    let input = parse_knowledge_package_file(&transfer).unwrap();
    let refs = &input.topics[0].source_refs;
    assert!(!refs.is_empty());

    for scenario in ["valid", "missing", "corrupt"] {
        let next = Arc::new(
            AppBootstrap::start(
                &dir.path().join(scenario),
                &dir.path().join(format!("cache-{scenario}")),
            )
            .unwrap(),
        );
        if scenario != "missing" {
            import_one(&next, "seed", &md);
        }
        let mut corrupt_path = None;
        if scenario == "corrupt" {
            let sha = input.topics[0].sources[0].sha256.as_deref().unwrap();
            let path = next.blobs.read().unwrap().resolve_blob_path(sha).unwrap();
            fs::write(
                &path,
                vec![b'X'; fs::metadata(&path).unwrap().len() as usize],
            )
            .unwrap();
            corrupt_path = Some(path);
        }
        let next_lib = LibraryService::new(next.clone());
        let imported = import_one(&next, "json-transfer", &transfer);
        let detail = next_lib.get_topic_detail(None, &imported).unwrap();
        let source = detail
            .sources
            .iter()
            .find(|source| source.filename == "original.md")
            .unwrap();
        let expected_missing = scenario != "valid";
        assert_eq!(source.is_missing, expected_missing, "{scenario}");
        let open = next_lib.prepare_external_source_file(None, &source.id);
        if expected_missing {
            assert_eq!(open.unwrap_err().code, "SOURCE_NOT_FOUND");
        } else {
            assert!(open.is_ok());
        }
        let output = dir.path().join(format!("returned-{scenario}.json"));
        next_lib
            .export_knowledge_json(None, &[imported], &output)
            .unwrap();
        let pkg = parse_knowledge_package_file(&output).unwrap();
        let actual: Vec<_> = pkg.topics[0]
            .source_refs
            .iter()
            .filter(|reference| reference.source_version_id == source.id)
            .collect();
        assert_eq!(actual.len(), refs.len(), "{scenario}");
        for reference in actual {
            assert_eq!(
                reference.availability,
                if expected_missing {
                    "missing"
                } else {
                    "available"
                }
            );
            assert!(refs
                .iter()
                .any(|original| original.locator_json == reference.locator_json
                    && original.quote == reference.quote
                    && original.reason == reference.reason));
        }
        if let Some(path) = corrupt_path {
            assert_eq!(fs::read(&path).unwrap()[0], b'X');
        }
    }
}

#[test]
fn legacy_search_reconciliation_drops_old_cloze_title_tokens() {
    let dir = tempdir().unwrap();
    let data = dir.path().join("data");
    let cache = dir.path().join("cache");
    let boot = Arc::new(AppBootstrap::start(&data, &cache).unwrap());
    let lib = LibraryService::new(boot.clone());
    let md = dir.path().join("legacy.md");
    fs::write(&md, "# Chương A\n## Bài A1\nZeramipho là tập hợp hữu hạn các bước xác định để giải quyết một bài toán cụ thể.\n").unwrap();
    let topic = import_one(&boot, "md-search", &md);
    let detail = lib.get_topic_detail_with_mode(None, &topic, true).unwrap();
    let q = detail
        .entities
        .iter()
        .find(|e| e.template_id.as_deref() == Some("Q-T04"))
        .unwrap();
    let q_id = q.id.clone();
    assert!(!lib
        .search(None, "Zeramipho", 50)
        .unwrap()
        .iter()
        .any(|h| h.entity_id == q_id));
    // The previous release indexed title_raw from the generated term and title_norm from that same title.
    boot.db.lock_writer().unwrap().execute(
        "UPDATE search_fts SET title_raw = 'Điền từ: Zeramipho', title_norm = 'dien tu zeramipho' WHERE entity_id = ?1",
        [&q_id],
    ).unwrap();
    drop(lib);
    drop(boot);
    let boot = Arc::new(AppBootstrap::start(&data, &cache).unwrap());
    let hits = LibraryService::new(boot)
        .search(None, "Zeramipho", 50)
        .unwrap();
    let hit = hits.iter().find(|h| h.entity_id == q_id);
    assert!(hit.is_none());
}

#[test]
fn duplicated_legacy_cloze_uses_the_clean_search_title() {
    let dir = tempdir().unwrap();
    let boot =
        Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let lib = LibraryService::new(boot.clone());
    let md = dir.path().join("cloze.md");
    fs::write(&md, "# Chương A\n## Bài A1\nZeramipho là tập hợp hữu hạn các bước xác định để giải quyết một bài toán cụ thể.\n").unwrap();
    let topic = import_one(&boot, "md-cloze", &md);
    let path = dir.path().join("legacy.json");
    lib.export_knowledge_json(None, &[topic], &path).unwrap();
    let mut pkg = parse_knowledge_package_file(&path).unwrap();
    let cloze = pkg.topics[0]
        .entities
        .iter_mut()
        .find(|node| {
            node.payload
                .as_ref()
                .is_some_and(|payload| payload.template_id() == "Q-T04")
        })
        .unwrap();
    cloze.title = "Điền từ: Zeramipho".into();
    fs::write(&path, serde_json::to_vec(&pkg).unwrap()).unwrap();
    let imported = import_one(&boot, "legacy-cloze", &path);
    let (copy, _) = lib
        .duplicate_topic("dup-cloze", None, &imported, Some("Bản sao"), None)
        .unwrap();
    let ids = [imported, copy.id];
    let hits = lib.search(None, "Zeramipho", 50).unwrap();
    assert!(hits
        .iter()
        .all(|hit| !ids.contains(&hit.topic_id) || hit.subtitle != "Q-T04"));
    let hits = lib.search(None, "Điền từ Bài A1", 50).unwrap();
    assert_eq!(
        hits.iter()
            .filter(|hit| ids.contains(&hit.topic_id) && hit.subtitle == "Q-T04")
            .count(),
        2
    );
}

#[test]
fn desktop_completion_rejects_missing_or_stale_slide_revisions() {
    let dir = tempdir().unwrap();
    let boot =
        Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let lib = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());
    let md = dir.path().join("slides.md");
    fs::write(&md, "# Chương A\n## Bài A1\nThuật toán là tập hợp hữu hạn các bước xác định để giải quyết một bài toán cụ thể.\n").unwrap();
    let topic = import_one(&boot, "lesson-source", &md);
    let detail = lib.get_topic_detail(None, &topic).unwrap();
    let lesson = detail
        .entities
        .iter()
        .find(|entity| entity.kind == "lesson")
        .unwrap();
    let lesson_revision = lesson.current_revision_id.as_deref().unwrap();
    let slides: Vec<_> = detail
        .entities
        .iter()
        .filter(|entity| entity.kind == "slide" && entity.parent_id.as_deref() == Some(&lesson.id))
        .map(|entity| SeenSlideRevision {
            slide_id: entity.id.clone(),
            revision_id: entity.current_revision_id.clone().unwrap(),
        })
        .collect();

    assert!(!slides.is_empty());
    let miss = learning
        .complete_lesson_checked("miss", None, &lesson.id, lesson_revision, &[])
        .unwrap_err();
    assert_eq!(miss.code, "SLIDES_NOT_ALL_SEEN");
    let mut stale = slides.clone();
    stale[0].revision_id = "obsolete".into();
    let conflict = learning
        .complete_lesson_checked("stale", None, &lesson.id, lesson_revision, &stale)
        .unwrap_err();
    assert_eq!(conflict.code, "REVISION_CONFLICT");
    assert_eq!(
        lib.get_topic_detail(None, &topic)
            .unwrap()
            .completed_lessons,
        0
    );
    assert!(
        learning
            .complete_lesson_checked("complete", None, &lesson.id, lesson_revision, &slides)
            .unwrap()
            .0
    );
    assert_eq!(
        lib.get_topic_detail(None, &topic)
            .unwrap()
            .completed_lessons,
        1
    );
}

#[test]
fn audit_fixes_dashboard_redaction_retry_flashcard_sql_and_markdown_fts_title() {
    let dir = tempdir().unwrap();
    let boot =
        Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let lib = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());

    // MEDIUM-23: importing Markdown whose lesson title matches cloze answer must not index raw answer before restart
    let md = dir.path().join("zeramipho.md");
    fs::write(
        &md,
        "# Chương Z\n## Zeramipho\nZeramipho là khái niệm quan trọng giúp hệ thống xử lý dữ liệu chính xác.\n",
    )
    .unwrap();
    let topic = import_one(&boot, "md-zeramipho", &md);
    let hits = lib.search(None, "Zeramipho", 50).unwrap();
    assert!(
        hits.iter().all(|hit| hit.topic_id != topic || hit.subtitle != "Q-T04"),
        "Q-T04 FTS title leaked answer before restart: {hits:?}"
    );

    // HIGH-03: get_dashboard_snapshot must redact practice answers for Gate-locked topics
    let dash = learning.get_dashboard_snapshot(None).unwrap();
    let dash_topic = dash
        .new_topics
        .iter()
        .chain(dash.recent_topics.iter())
        .find(|t| t.id == topic)
        .expect("topic should appear in dashboard snapshot");
    for entity in &dash_topic.entities {
        if matches!(entity.kind.as_str(), "flashcard" | "question" | "game_content") {
            assert!(entity.payload.get("answer").is_none());
            assert!(entity.payload.get("definition").is_none());
            assert!(entity.payload.get("correct_id").is_none());
            assert!(entity.payload.get("reference_answer").is_none());
        }
    }

    // HIGH-02: retry flashcard session must not crash with SQL column mismatch
    let detail = lib.get_topic_detail(None, &topic).unwrap();
    let chapter = detail.entities.iter().find(|e| e.kind == "chapter").unwrap();
    let lesson = detail.entities.iter().find(|e| e.kind == "lesson").unwrap();
    let slides: Vec<_> = detail
        .entities
        .iter()
        .filter(|e| e.kind == "slide" && e.parent_id.as_deref() == Some(&lesson.id))
        .map(|e| SeenSlideRevision {
            slide_id: e.id.clone(),
            revision_id: e.current_revision_id.clone().unwrap(),
        })
        .collect();
    learning
        .complete_lesson_checked(
            "complete-z",
            None,
            &lesson.id,
            lesson.current_revision_id.as_deref().unwrap(),
            &slides,
        )
        .unwrap();
    learning
        .complete_chapter_summary("summary-z", None, &chapter.id)
        .unwrap();

    // Start a retry flashcard session (should return NO_ITEMS or Ok, never READ_FAILED SQL error)
    let retry_res = learning.start_or_resume_session(
        "retry-fc",
        None,
        "retry",
        Some(&topic),
        None,
        "flashcard",
        "extra",
        None,
        None,
        None,
    );
    if let Err(err) = retry_res {
        assert_ne!(err.code, "READ_FAILED", "SQL error in retry flashcard: {err:?}");
    }

    // R2-HIGH-04: G-T02 "Hiện đáp án" ({ reveal_answer: true }) must still resolve after a prior wrong attempt
    let gt02_payload: knowledge_desktop_lib::domain::types::TemplatePayload =
        serde_json::from_value(serde_json::json!({
            "template_id": "G-T02",
            "ordered_steps": [
                { "id": "s1", "text": "Bước 1" },
                { "id": "s2", "text": "Bước 2" },
                { "id": "s3", "text": "Bước 3" }
            ]
        }))
        .unwrap();
    let (gt02_entity, _) = lib
        .create_practice_entity(
            "create-gt02-r2",
            None,
            &topic,
            Some(&lesson.id),
            "Quy trình kiểm thử",
            &gt02_payload,
        )
        .unwrap();
    let (game_sess, _) = learning
        .start_or_resume_session(
            "start-gt02-r2",
            None,
            "topic",
            Some(&topic),
            None,
            "game",
            "practice",
            Some("G-T02"),
            None,
            None,
        )
        .unwrap();
    let round = game_sess
        .items
        .iter()
        .find(|i| i.entity_id == gt02_entity.id)
        .expect("G-T02 round should be in session");
    // 1. Submit a wrong order first -> phase = feedback, first_outcome = wrong
    let (after_wrong, _) = learning
        .submit_game_action_checked(
            "gt02-wrong",
            None,
            &game_sess.id,
            &round.id,
            &serde_json::json!({ "step_ids": ["s3", "s2", "s1"] }),
            game_sess.lease_id.as_deref(),
            Some(game_sess.session_version),
        )
        .unwrap();
    let wrong_item = after_wrong.items.iter().find(|i| i.id == round.id).unwrap();
    assert_eq!(wrong_item.phase, "feedback");
    assert_eq!(wrong_item.first_outcome.as_deref(), Some("wrong"));
    // 2. Call mark_item_assisted (returns false under F3-22) then submit reveal_answer: true
    let _ = learning.mark_item_assisted_checked(
        "gt02-assist",
        None,
        &game_sess.id,
        &round.id,
        after_wrong.lease_id.as_deref(),
        Some(after_wrong.session_version),
    );
    let (after_reveal, _) = learning
        .submit_game_action_checked(
            "gt02-reveal",
            None,
            &game_sess.id,
            &round.id,
            &serde_json::json!({ "reveal_answer": true }),
            after_wrong.lease_id.as_deref(),
            Some(after_wrong.session_version),
        )
        .unwrap();
    let revealed_item = after_reveal.items.iter().find(|i| i.id == round.id).unwrap();
    assert_eq!(revealed_item.phase, "resolved");
    assert_eq!(revealed_item.first_outcome.as_deref(), Some("wrong"));
    let steps = revealed_item.public_payload["ordered_steps"].as_array().unwrap();
    assert_eq!(steps[0]["id"], "s1");
    assert_eq!(steps[1]["id"], "s2");
    assert_eq!(steps[2]["id"], "s3");

    // R3-HIGH-01: practice_attempts row for reveal_answer must record assisted = 1 & outcome = 'assisted'
    let (_, (att_assisted, att_outcome)) = boot
        .db
        .with_read(None, |conn, _| {
            let row: (i64, String) = conn
                .query_row(
                    "SELECT assisted, outcome FROM practice_attempts WHERE item_id = ?1 ORDER BY committed_at DESC, rowid DESC LIMIT 1",
                    [&round.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            Ok(row)
        })
        .unwrap();
    assert_eq!(att_assisted, 1);
    assert_eq!(att_outcome, "assisted");
}

#[test]
fn audit_remediation_redaction_credit_gt04_detach_and_maintenance() {
    let dir = tempdir().unwrap();
    let boot =
        Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let lib = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());

    let md = dir.path().join("pairs_and_credit.md");
    fs::write(
        &md,
        "# Chương 1\n## Bài 1\nAlpha là giao thức tầng ứng dụng.\n\nBeta là giao thức tầng vận chuyển.\n",
    )
    .unwrap();
    let topic = import_one(&boot, "imp-pairs", &md);

    // BUG-01: Locked G-T01 must redact `pairs` before unlocking chapter
    let locked_detail = lib.get_topic_detail(None, &topic).unwrap();
    let gt01_locked = locked_detail
        .entities
        .iter()
        .find(|e| e.template_id.as_deref() == Some("G-T01"))
        .expect("markdown with 2 definitions synthesizes G-T01");
    assert!(
        gt01_locked.payload.get("pairs").is_none(),
        "locked G-T01 leaked pairs: {}",
        gt01_locked.payload
    );

    // Unlock chapter
    let chapter = locked_detail.entities.iter().find(|e| e.kind == "chapter").unwrap();
    let lesson = locked_detail.entities.iter().find(|e| e.kind == "lesson").unwrap();
    let slides: Vec<_> = locked_detail
        .entities
        .iter()
        .filter(|e| e.kind == "slide" && e.parent_id.as_deref() == Some(&lesson.id))
        .map(|e| SeenSlideRevision {
            slide_id: e.id.clone(),
            revision_id: e.current_revision_id.clone().unwrap(),
        })
        .collect();
    learning
        .complete_lesson_checked(
            "unlock-les",
            None,
            &lesson.id,
            lesson.current_revision_id.as_deref().unwrap(),
            &slides,
        )
        .unwrap();
    learning.complete_chapter_summary("unlock-sum", None, &chapter.id).unwrap();

    // Unlocked G-T01 exposes pairs
    let unlocked_detail = lib.get_topic_detail(None, &topic).unwrap();
    let gt01_unlocked = unlocked_detail
        .entities
        .iter()
        .find(|e| e.id == gt01_locked.id)
        .unwrap();
    assert!(gt01_unlocked.payload.get("pairs").is_some());

    // BUG-07: G-T04 linked to Q-T04 with duplicate blank answer text grades swapped tokens as correct
    let qt04_payload: knowledge_desktop_lib::domain::types::TemplatePayload =
        serde_json::from_value(serde_json::json!({
            "template_id": "Q-T04",
            "text": "Giao thức {{blank:b1}} và {{blank:b2}} dùng chung tên.",
            "blanks": [
                { "id": "b1", "accepted_answers": ["HTTP"] },
                { "id": "b2", "accepted_answers": ["HTTP"] }
            ],
            "normalization": { "trim": true, "collapse_whitespace": true, "case_insensitive": true, "preserve_accents": true }
        }))
        .unwrap();
    let (qt04_ent, _) = lib
        .create_practice_entity("mk-qt04", None, &topic, Some(&lesson.id), "Cloze dup", &qt04_payload)
        .unwrap();
    let gt04_payload: knowledge_desktop_lib::domain::types::TemplatePayload =
        serde_json::from_value(serde_json::json!({
            "template_id": "G-T04",
            "cloze_ref": qt04_ent.id
        }))
        .unwrap();
    let (gt04_ent, _) = lib
        .create_practice_entity("mk-gt04", None, &topic, Some(&lesson.id), "Game cloze", &gt04_payload)
        .unwrap();

    // BUG-06: Wrong G-T04 attempt (`phase == "feedback"`) must keep `mapping` redacted
    let (g4_sess, _) = learning
        .start_or_resume_session(
            "start-g4",
            None,
            "chapter",
            Some(&topic),
            Some(&chapter.id),
            "game",
            "practice",
            Some("G-T04"),
            None,
            None,
        )
        .unwrap();
    let g4_item = g4_sess.items.iter().find(|i| i.entity_id == gt04_ent.id).unwrap();
    let bank=&g4_item.public_payload["word_bank"];
    let (after_wrong_g4, _) = learning
        .submit_game_action_checked(
            "g4-wrong",
            None,
            &g4_sess.id,
            &g4_item.id,
            &serde_json::json!({ "assignments": { "b1": bank[0]["id"], "b2": bank[0]["id"] } }),
            g4_sess.lease_id.as_deref(),
            Some(g4_sess.session_version),
        )
        .unwrap();
    let feedback_g4 = after_wrong_g4.items.iter().find(|i| i.id == g4_item.id).unwrap();
    assert_eq!(feedback_g4.phase, "feedback");
    assert!(
        feedback_g4.public_payload.get("mapping").is_none(),
        "G-T04 feedback phase leaked mapping: {}",
        feedback_g4.public_payload
    );

    // Swapped tokens tok-b2 -> b1, tok-b1 -> b2 must grade as correct
    let (mut cur_g4, _) = learning
        .submit_game_action_checked(
            "g4-swap-ok",
            None,
            &g4_sess.id,
            &g4_item.id,
            &serde_json::json!({ "assignments": { "b1": bank[1]["id"], "b2": bank[0]["id"] } }),
            after_wrong_g4.lease_id.as_deref(),
            Some(after_wrong_g4.session_version),
        )
        .unwrap();
    let solved_g4 = cur_g4.items.iter().find(|i| i.id == g4_item.id).unwrap();
    assert_eq!(solved_g4.phase, "resolved");
    assert_eq!(solved_g4.latest_outcome.as_deref(), Some("correct"));
    // Finish any other synthesized G-T04 items in g4_sess so g4_sess completes cleanly
    for idx in 0..cur_g4.items.len() {
        let item = cur_g4.items[idx].clone();
        if item.phase == "resolved" {
            continue;
        }
        let (next_g4, _) = learning
            .submit_game_action_checked(
                &format!("g4-reveal-{idx}"),
                None,
                &cur_g4.id,
                &item.id,
                &serde_json::json!({ "reveal_answer": true }),
                cur_g4.lease_id.as_deref(),
                Some(cur_g4.session_version),
            )
            .unwrap();
        cur_g4 = next_g4;
    }
    assert_eq!(cur_g4.status, "completed_full");

    // BUG-02: Completing remaining G-T01 session in same chapter grants chapter game credit cumulatively
    let (g1_sess, _) = learning
        .start_or_resume_session(
            "start-g1",
            None,
            "chapter",
            Some(&topic),
            Some(&chapter.id),
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    let mut cur_sess = g1_sess;
    for idx in 0..cur_sess.items.len() {
        let item = cur_sess.items[idx].clone();
        let private: String = boot.db.lock_writer().unwrap().query_row("SELECT snapshot_json FROM session_items WHERE id=?1",[&item.id],|r|r.get(0)).unwrap();
        let private: serde_json::Value=serde_json::from_str(&private).unwrap();
        for (pair_idx,entry) in private["matching_v1"]["entries"].as_array().unwrap().iter().enumerate() {
            let (next_sess, _) = learning.submit_game_action_checked(
                &format!("g1-solve-{idx}-{pair_idx}"), None, &cur_sess.id, &item.id,
                &serde_json::json!({"match_pair":{"left_id":entry["left"],"right_id":entry["right"]}}),
                cur_sess.lease_id.as_deref(), Some(cur_sess.session_version),
            ).unwrap();
            cur_sess = next_sess;
        }
    }
    assert_eq!(cur_sess.status, "completed_full");
    // Complete any remaining game types (G-T02, G-T03) if synthesized for this chapter
    for gt in ["G-T02", "G-T03"] {
        if let Ok((mut gs, _)) = learning.start_or_resume_session(
            &format!("start-{gt}"),
            None,
            "chapter",
            Some(&topic),
            Some(&chapter.id),
            "game",
            "practice",
            Some(gt),
            None,
            None,
        ) {
            for idx in 0..gs.items.len() {
                let item = gs.items[idx].clone();
                if item.phase == "resolved" { continue; }
                let action = if gt == "G-T03" {
                    let ent = unlocked_detail.entities.iter().find(|e| e.id == item.entity_id).unwrap();
                    let q = ent.payload["question_ref"].as_str().and_then(|id|unlocked_detail.entities.iter().find(|e|e.id==id)).unwrap_or(ent);
                    let text = &q.payload["options"].as_array().unwrap().iter().find(|v|v["id"]==q.payload["correct_id"]).unwrap()["text"];
                    let chosen = item.public_payload["options"].as_array().unwrap().iter().find(|v|&v["text"]==text).unwrap();
                    serde_json::json!({ "option_id": chosen["id"] })
                } else {
                    serde_json::json!({ "reveal_answer": true })
                };
                let (next_gs, _) = learning
                    .submit_game_action_checked(
                        &format!("{gt}-solve-{idx}"),
                        None,
                        &gs.id,
                        &item.id,
                        &action,
                        gs.lease_id.as_deref(),
                        Some(gs.session_version),
                    )
                    .unwrap();
                gs = next_gs;
            }
            assert_eq!(gs.status, "completed_full");
        }
    }
    let (_, credit_count): (_, i64) = boot
        .db
        .with_read(None, |conn, _| {
            conn.query_row(
                "SELECT COUNT(*) FROM practice_credits WHERE chapter_id = ?1 AND mode = 'game'",
                [&chapter.id],
                |r| r.get(0),
            )
            .map_err(|e| knowledge_desktop_lib::domain::types::DomainError::new("READ_FAILED", e.to_string(), true))
        })
        .unwrap();
    assert_eq!(credit_count, 1, "cumulative game sessions should grant chapter practice credit");

    // BUG-22: detach_source marks unused blob gc_pending & no-ops on missing source
    // Soft-delete topic entities so only topic_documents holds the source blob before detaching.
    boot.db
        .with_write("", None, "test_soft_delete_ents", &serde_json::json!({}), |ctx| {
            ctx.tx.execute("UPDATE entities SET deleted_at = 1 WHERE topic_id = ?1", [&topic]).unwrap();
            Ok(())
        })
        .unwrap();
    let src_id = unlocked_detail.sources[0].id.clone();
    let (detached_ok, det_evs) = lib.detach_source("det-1", None, &topic, &src_id).unwrap();
    assert!(detached_ok);
    assert!(!det_evs.is_empty());
    let (detached_noop, noop_evs) = lib.detach_source("det-2", None, &topic, &src_id).unwrap();
    assert!(!detached_noop);
    assert!(noop_evs.is_empty());
    let (_, ready_blobs): (_, i64) = boot
        .db
        .with_read(None, |conn, _| {
            conn.query_row(
                "SELECT COUNT(*) FROM source_blobs WHERE state = 'ready'",
                [],
                |r| r.get(0),
            )
            .map_err(|e| knowledge_desktop_lib::domain::types::DomainError::new("READ_FAILED", e.to_string(), true))
        })
        .unwrap();
    assert_eq!(ready_blobs, 0, "unreferenced source blob should not remain ready after detach");
}

#[test]
fn ocr_remediation_redacts_topic_mutations_and_excludes_game_feedback_from_credit() {
    let dir = tempdir().unwrap();
    let boot = Arc::new(
        AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap(),
    );
    let lib = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());

    let md = dir.path().join("ocr-reg.md");
    fs::write(
        &md,
        "# Chương 1\n## Bài 1\nAlpha là giao thức tầng ứng dụng.\n\nBeta là giao thức tầng vận chuyển.\n",
    )
    .unwrap();
    let tid = import_one(&boot, "imp-ocr-reg", &md);
    let init_detail = lib.get_topic_detail(None, &tid).unwrap();
    let ch_id = init_detail.entities.iter().find(|e| e.kind == "chapter").unwrap().id.clone();
    let les = init_detail.entities.iter().find(|e| e.kind == "lesson").unwrap().clone();
    let gt02_payload: knowledge_desktop_lib::domain::types::TemplatePayload =
        serde_json::from_value(serde_json::json!({
            "template_id": "G-T02",
            "title": "Sắp xếp bước",
            "instruction": "Sắp xếp đúng thứ tự",
            "ordered_steps": [
                { "id": "step-1", "text": "Bước 1" },
                { "id": "step-2", "text": "Bước 2" }
            ]
        }))
        .unwrap();
    lib.create_practice_entity("mk-gt02-reg", None, &tid, Some(&les.id), "Game Order", &gt02_payload)
        .unwrap();

    // update_topic_metadata & duplicate_topic must redact locked payloads.
    let (renamed, _) = lib
        .update_topic_metadata("upd-meta-1", None, &tid, "OCR Renamed", "desc", None)
        .unwrap();
    let card_upd = renamed.entities.iter().find(|e| e.kind == "flashcard").unwrap();
    assert!(card_upd.payload.get("definition").is_none());
    let g1_upd = renamed
        .entities
        .iter()
        .find(|e| e.template_id.as_deref() == Some("G-T01"))
        .unwrap();
    assert!(g1_upd.payload.get("pairs").is_none());

    let (dup, _) = lib.duplicate_topic("dup-1", None, &tid, None, None).unwrap();
    let dup_g1 = dup
        .entities
        .iter()
        .find(|e| e.template_id.as_deref() == Some("G-T01"))
        .unwrap();
    assert!(dup_g1.payload.get("pairs").is_none());

    // Complete lesson slide & chapter summary so chapter games become eligible.
    let detail = lib.get_topic_detail(None, &tid).unwrap();
    let slides: Vec<_> = detail
        .entities
        .iter()
        .filter(|e| e.kind == "slide" && e.parent_id.as_deref() == Some(&les.id))
        .map(|e| SeenSlideRevision {
            slide_id: e.id.clone(),
            revision_id: e.current_revision_id.clone().unwrap(),
        })
        .collect();
    learning
        .complete_lesson_checked(
            "comp-les-1",
            None,
            &les.id,
            les.current_revision_id.as_deref().unwrap(),
            &slides,
        )
        .unwrap();
    learning.complete_chapter_summary("comp-sum-1", None, &ch_id).unwrap();

    // Start G-T01, submit WRONG action -> item enters phase='feedback', then end early ('completed_partial').
    let (mut g1_sess, _) = learning
        .start_or_resume_session(
            "g1-start",
            None,
            "chapter",
            Some(&tid),
            Some(&ch_id),
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    let g1_item_id = g1_sess.items[0].id.clone();
    (g1_sess, _) = learning
        .submit_game_action_checked(
            "g1-wrong",
            None,
            &g1_sess.id,
            &g1_item_id,
            &serde_json::json!({ "pairs": {} }),
            g1_sess.lease_id.as_deref(),
            Some(g1_sess.session_version),
        )
        .unwrap();
    assert_eq!(g1_sess.items[0].phase, "feedback");
    let (ended_g1, _) = learning
        .finish_or_pause_session_checked(
            "g1-end",
            None,
            &g1_sess.id,
            true,
            1000,
            g1_sess.lease_id.as_deref(),
            Some(g1_sess.session_version),
        )
        .unwrap();
    assert_eq!(ended_g1.status, "completed_partial");

    // Complete G-T02 fully; G-T01 was unresolved ('feedback'), so chapter credit MUST NOT be granted.
    let (mut g2_sess, _) = learning
        .start_or_resume_session(
            "g2-start",
            None,
            "chapter",
            Some(&tid),
            Some(&ch_id),
            "game",
            "practice",
            Some("G-T02"),
            None,
            None,
        )
        .unwrap();
    let g2_item_id = g2_sess.items[0].id.clone();
    (g2_sess, _) = learning
        .submit_game_action_checked(
            "g2-solve",
            None,
            &g2_sess.id,
            &g2_item_id,
            &serde_json::json!({ "reveal_answer": true }),
            g2_sess.lease_id.as_deref(),
            Some(g2_sess.session_version),
        )
        .unwrap();
    assert_eq!(g2_sess.status, "completed_full");

    let (_, credit_count): (_, i64) = boot
        .db
        .with_read(None, |conn, _| {
            conn.query_row(
                "SELECT COUNT(*) FROM practice_credits WHERE chapter_id = ?1 AND mode = 'game'",
                [&ch_id],
                |r| r.get(0),
            )
            .map_err(|e| knowledge_desktop_lib::domain::types::DomainError::new("READ_FAILED", e.to_string(), true))
        })
        .unwrap();
    assert_eq!(credit_count, 0, "unresolved game feedback round must not count toward chapter credit");
}
