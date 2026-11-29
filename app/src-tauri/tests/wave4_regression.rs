use knowledge_desktop_lib::app_services::bootstrap::AppBootstrap;
use knowledge_desktop_lib::app_services::import_service::{ImportService, StartImportPayload};
use knowledge_desktop_lib::app_services::learning_service::{LearningService, SeenSlideRevision};
use knowledge_desktop_lib::app_services::library_service::LibraryService;
use knowledge_desktop_lib::domain::types::SYSTEM_UNCLASSIFIED_FOLDER_ID;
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

use knowledge_desktop_lib::domain::types::TemplatePayload;
use serde_json::json;
fn seed(boot: &Arc<AppBootstrap>, dir: &Path) -> String {
    let p = dir.join("seed.md");
    fs::write(&p,"# Chương A\n## Bài A\nThuật toán là tập hợp hữu hạn các bước xử lý có thứ tự để giải quyết bài toán.\n").unwrap();
    import_one(boot, "seed", &p)
}
fn boot(dir: &Path) -> Arc<AppBootstrap> {
    Arc::new(AppBootstrap::start(&dir.join("data"), &dir.join("cache")).unwrap())
}
fn complete_chapter(b: &Arc<AppBootstrap>, t: &str) -> String {
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let detail = lib.get_topic_detail(None, t).unwrap();
    for les in detail.entities.iter().filter(|e| e.kind == "lesson") {
        let slides = detail
            .entities
            .iter()
            .filter(|e| e.kind == "slide" && e.parent_id.as_deref() == Some(&les.id))
            .map(|e| SeenSlideRevision {
                slide_id: e.id.clone(),
                revision_id: e.current_revision_id.clone().unwrap(),
            })
            .collect::<Vec<_>>();
        learn
            .complete_lesson_checked(
                &format!("read-{}", les.id),
                None,
                &les.id,
                les.current_revision_id.as_deref().unwrap(),
                &slides,
            )
            .unwrap();
    }
    let ch = detail
        .entities
        .iter()
        .find(|e| e.kind == "chapter")
        .unwrap();
    learn
        .complete_chapter_summary(&format!("complete-summary-{}", ch.id), None, &ch.id)
        .unwrap();
    ch.id.clone()
}

#[test]
fn wave4_ku_report_accepts_canonical_kind() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let t = seed(&b, d.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let detail = lib.get_topic_detail_with_mode(None, &t, true).unwrap();
    let ku = detail.entities.iter().find(|e| e.kind == "ku").unwrap();
    let (i, _) = learn
        .report_content_issue(
            "report-ku",
            None,
            &ku.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    assert!(lib
        .get_topic_detail_with_mode(None, &t, true)
        .unwrap()
        .issues
        .iter()
        .any(|x| x.id == i && x.target_entity_id.as_deref() == Some(&ku.id)));
}
fn matching_fixture() -> (
    tempfile::TempDir,
    Arc<AppBootstrap>,
    LearningService,
    String,
) {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let (t, _) = lib.create_topic("topic", None, "Game", "", None).unwrap();
    let p:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T01","pairs":[{"id":"a","left":"Alpha","right":"First"},{"id":"b","left":"Beta","right":"Second"}]})).unwrap();
    lib.create_practice_entity("game", None, &t.id, None, "Matching", &p)
        .unwrap();
    (d, b, learn, t.id)
}
#[test]
fn wave4_matching_hides_unrevealed_mapping() {
    let (_d, _b, l, t) = matching_fixture();
    let (s, _) = l
        .start_or_resume_session(
            "start",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    assert!(
        s.items[0].public_payload.get("pairs").is_none(),
        "unrevealed answer pairs leaked"
    );
}
#[test]
fn wave4_matching_reveal_after_wrong_is_assisted() {
    let (_d, b, l, t) = matching_fixture();
    let (s, _) = l
        .start_or_resume_session(
            "start",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    l.submit_game_action("wrong", None, &s.id, &s.items[0].id, &json!({"pairs":{}}))
        .unwrap();
    let (out, _) = l
        .submit_game_action(
            "reveal",
            None,
            &s.id,
            &s.items[0].id,
            &json!({"reveal_answer":true}),
        )
        .unwrap();
    assert_eq!(out.items[0].latest_outcome.as_deref(), Some("assisted"));
    assert_eq!(out.items[0].first_outcome.as_deref(), Some("wrong"));
    assert_eq!(out.result_summary.as_ref().unwrap().independent_wrong, 1);
    assert_eq!(out.result_summary.as_ref().unwrap().independent_correct, 0);
    assert_eq!(
        b.db.lock_writer()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM flashcard_schedules", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}
#[test]
fn wave4_grade_snapshot_has_no_stale_quote() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let t = seed(&b, d.path());
    let ch = complete_chapter(&b, &t);
    let l = LearningService::new(b);
    let (s, _) = l
        .start_or_resume_session(
            "start",
            None,
            "chapter",
            Some(&t),
            Some(&ch),
            "flashcard",
            "new",
            None,
            None,
            None,
        )
        .unwrap();
    let item = &s.items[0];
    l.reveal_flashcard("reveal", None, &s.id, &item.id).unwrap();
    let (s, _) = l
        .grade_flashcard("grade", None, &s.id, &item.id, 3)
        .unwrap();
    assert!(s
        .items
        .iter()
        .find(|i| i.id == item.id)
        .unwrap()
        .quote
        .is_none());
    let (s, _) = l.undo_flashcard_grade("undo", None, &s.id).unwrap();
    assert!(s
        .items
        .iter()
        .find(|i| i.id == item.id)
        .unwrap()
        .quote
        .is_some());
}

#[test]
fn wave4_library_benchmark() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    static QUERIES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe extern "C" fn trace(
        _: u32,
        _: *mut std::ffi::c_void,
        _: *mut std::ffi::c_void,
        _: *mut std::ffi::c_void,
    ) -> i32 {
        QUERIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        0
    }
    {
        let c = b.db.lock_writer().unwrap();
        // SAFETY: the writer guard keeps this connection alive while registering.
        // The callback has static lifetime, ignores all pointers and only increments
        // an atomic counter; SQLite removes it when the connection is closed.
        unsafe {
            rusqlite::ffi::sqlite3_trace_v2(c.handle(), 1, Some(trace), std::ptr::null_mut());
        }
    }
    let mut times = Vec::new();
    for n in 0..50 {
        let (t, _) = lib
            .create_topic(&format!("t-{n}"), None, &format!("Topic {n}"), "", None)
            .unwrap();
        {
            let mut c = b.db.lock_writer().unwrap();
            let tx = c.transaction().unwrap();
            for i in 0..100 {
                let id = format!("card-{n}-{i}");
                let rev = format!("rev-{n}-{i}");
                tx.execute("INSERT INTO entities(id,topic_id,kind,template_id,status,origin,current_revision_id,recall_revision_id,created_at,updated_at) VALUES (?1,?2,'flashcard','F-T01','valid','user',?3,?3,0,0)",rusqlite::params![id,t.id,rev]).unwrap();
                tx.execute("INSERT INTO content_revisions(id,entity_id,origin,revision_class,title,payload_json,payload_hash,semantic_hash,created_at) VALUES (?1,?2,'user','semantic','Card','{\"template_id\":\"F-T01\",\"question\":\"Question\",\"answer\":\"Answer\"}','h','h',0)",rusqlite::params![rev,id]).unwrap();
            }
            tx.commit().unwrap();
        }
        if [0, 9, 49].contains(&n) {
            let warm = lib.get_library_snapshot(None, None, None).unwrap();
            assert_eq!(warm.len(), n + 1);
            let mut samples = Vec::new();
            for _ in 0..5 {
                QUERIES.store(0, std::sync::atomic::Ordering::Relaxed);
                let clock = std::time::Instant::now();
                let projection = lib.get_library_snapshot(None, None, None).unwrap();
                assert_eq!(
                    projection.iter().map(|t| t.entities.len()).sum::<usize>(),
                    (n + 1) * 100
                );
                samples.push((
                    clock.elapsed().as_micros(),
                    QUERIES.load(std::sync::atomic::Ordering::Relaxed),
                ));
            }
            samples.sort();
            assert!(
                samples
                    .iter()
                    .all(|(_, queries)| *queries <= (n + 1) * 8 + 10),
                "queries grew per item: {:?}",
                samples
            );
            for topic in warm.iter().take(1).chain(warm.iter().rev().take(1)) {
                let detail = lib.get_topic_detail(None, &topic.id).unwrap();
                assert_eq!(
                    serde_json::to_value(topic).unwrap(),
                    serde_json::to_value(detail).unwrap()
                );
            }
            times.push((n + 1, samples));
        }
    }
    println!("LIBRARY_BENCHMARK {:?}", times);
}

#[test]
fn wave4_matching_round_trip_tokens_rollback_and_idempotency() {
    let (_d, b, l, t) = matching_fixture();
    let (s, _) = l
        .start_or_resume_session(
            "start",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    let item = &s.items[0];
    let raw: String =
        b.db.lock_writer()
            .unwrap()
            .query_row(
                "SELECT snapshot_json FROM session_items WHERE id=?1",
                [&item.id],
                |r| r.get(0),
            )
            .unwrap();
    let raw: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let entries = raw["matching_v1"]["entries"].as_array().unwrap();
    assert_ne!(entries[0]["left"], entries[0]["right"]);
    let meta = b.db.current_meta().unwrap();
    let before_bad = matching_store(&b, &s.id);
    assert!(l
        .submit_game_action(
            "bad",
            None,
            &s.id,
            &item.id,
            &json!({"match_pair":{"left_id":entries[0]["left"],"right_id":"fake"}})
        )
        .is_err());
    assert_eq!(
        b.db.current_meta().unwrap().data_revision,
        meta.data_revision
    );
    assert_eq!(matching_store(&b, &s.id), before_bad);
    matching_elapsed(&b, &s.id, 10_000);
    let action =
        json!({"match_pair":{"left_id":entries[0]["left"],"right_id":entries[0]["right"]}});
    let (partial, _) = l
        .submit_game_action("pair1", None, &s.id, &item.id, &action)
        .unwrap();
    assert!(partial.active_duration_ms >= 10_000);
    matching_clock(&b, &partial);
    assert_eq!(partial.items[0].phase, "front");
    assert_eq!(
        partial.items[0].public_payload["matched_pairs"]
            .as_object()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        b.db.lock_writer()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM practice_attempts", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    matching_elapsed(&b, &s.id, 5_000);
    let before_replay = matching_store(&b, &s.id);
    let (replay, events) = l
        .submit_game_action("pair1", None, &s.id, &item.id, &action)
        .unwrap();
    assert!(events.is_empty());
    assert_eq!(replay.session_version, partial.session_version);
    assert_eq!(replay.active_duration_ms, partial.active_duration_ms);
    assert_eq!(matching_store(&b, &s.id), before_replay);
    let stale = l
        .submit_game_action_checked(
            "stale-time",
            None,
            &s.id,
            &item.id,
            &action,
            s.lease_id.as_deref(),
            Some(s.session_version),
        )
        .unwrap_err();
    assert_eq!(stale.code, "SESSION_VERSION_CONFLICT");
    assert_eq!(matching_store(&b, &s.id), before_replay);
    l.finish_or_pause_session("pause", None, &s.id, false, 0)
        .unwrap();
    let l = LearningService::new(b.clone());
    let (resumed, _) = l
        .start_or_resume_session(
            "resume",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            Some(&s.id),
        )
        .unwrap();
    assert_eq!(
        resumed.items[0].public_payload["left_items"],
        partial.items[0].public_payload["left_items"]
    );
    assert_eq!(
        resumed.items[0].public_payload["matched_pairs"],
        partial.items[0].public_payload["matched_pairs"]
    );
    let (done, _) = l
        .submit_game_action(
            "pair2",
            None,
            &s.id,
            &item.id,
            &json!({"match_pair":{"left_id":entries[1]["left"],"right_id":entries[1]["right"]}}),
        )
        .unwrap();
    assert_eq!(done.status, "completed_full");
    assert_eq!(done.items[0].latest_outcome.as_deref(), Some("correct"));
    assert_eq!(
        b.db.lock_writer()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM practice_attempts", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn wave4_blocked_global_keeps_one_queue_until_explicit_finish() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let t = seed(&b, d.path());
    complete_chapter(&b, &t);
    let lib = LibraryService::new(b.clone());
    let l = LearningService::new(b.clone());
    let (s, _) = l
        .start_or_resume_session(
            "start-global",
            None,
            "global",
            None,
            None,
            "flashcard",
            "new",
            None,
            None,
            None,
        )
        .unwrap();
    l.finish_or_pause_session("pause", None, &s.id, false, 0)
        .unwrap();
    let summary = lib
        .get_topic_detail(None, &t)
        .unwrap()
        .entities
        .into_iter()
        .find(|e| e.kind == "summary")
        .unwrap();
    let (issue, _) = l
        .report_content_issue(
            "block",
            None,
            &summary.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    let p = d.path().join("other.md");
    fs::write(&p,"# B\n## Lesson B\nBiến số là một đại lượng có thể nhận các giá trị khác nhau trong biểu thức.\n").unwrap();
    let other = import_one(&b, "other", &p);
    complete_chapter(&b, &other);
    let dash = l.get_dashboard_snapshot(None).unwrap();
    assert_eq!(
        dash.daily_review.reason.as_deref(),
        Some("session_temporarily_blocked")
    );
    assert_eq!(dash.daily_review.session_id.as_deref(), Some(s.id.as_str()));
    let before = b.db.current_meta().unwrap();
    let err = l
        .start_or_resume_session(
            "blocked",
            None,
            "global",
            None,
            None,
            "flashcard",
            "new",
            None,
            None,
            None,
        )
        .unwrap_err();
    assert_eq!(err.code, "NO_ELIGIBLE_CONTENT");
    assert!(err.details.unwrap().contains_key("blocked_session"));
    assert_eq!(
        before.data_revision,
        b.db.current_meta().unwrap().data_revision
    );
    let queues:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM learning_sessions WHERE scope_kind='global' AND submode='new' AND status IN ('active','paused')",[],|r|r.get(0)).unwrap();
    assert_eq!(queues, 1);
    lib.resolve_or_dismiss_issue("restore", None, &issue, "dismiss")
        .unwrap();
    let (resumed, _) = l
        .start_or_resume_session(
            "resume",
            None,
            "global",
            None,
            None,
            "flashcard",
            "new",
            None,
            None,
            Some(&s.id),
        )
        .unwrap();
    assert_eq!(resumed.id, s.id);
    assert_eq!(resumed.items.len(), s.items.len());
    l.report_content_issue(
        "block-again",
        None,
        &summary.id,
        "incorrect",
        "",
        None,
        None,
        false,
    )
    .unwrap();
    let (end, _) = l
        .finish_or_pause_session("explicit-finish", None, &s.id, true, 0)
        .unwrap();
    assert_eq!(end.status, "completed_partial");
    let (next, _) = l
        .start_or_resume_session(
            "next",
            None,
            "global",
            None,
            None,
            "flashcard",
            "new",
            None,
            None,
            None,
        )
        .unwrap();
    assert_ne!(next.id, s.id);
    assert!(next
        .items
        .iter()
        .all(|i| !s.items.iter().any(|old| old.entity_id == i.entity_id)));
}

#[test]
fn wave4_txt_view_and_locator_use_the_same_crlf_normalization() {
    use knowledge_desktop_lib::domain::types::SourceLocator;
    use knowledge_desktop_lib::infra::extractors::text::{extract_text_bytes, read_text_for_view};
    let d = tempdir().unwrap();
    let p = d.path().join("file.txt");
    let bytes = "Tiêu đề\r\n\r\nNội dung có dấu.\r\nDòng tiếp theo.".as_bytes();
    fs::write(&p, bytes).unwrap();
    let view = read_text_for_view(&p).unwrap();
    let extracted = extract_text_bytes(bytes, "file.txt").unwrap();
    for block in extracted.blocks {
        if let SourceLocator::TextBlock {
            start_byte,
            end_byte,
            ..
        } = block.locator
        {
            assert_eq!(view[start_byte..end_byte].trim(), block.raw_text);
        }
    }
}

#[test]
fn wave4_checkpoint_traversal_and_symlink_are_ignored_on_retry() {
    for attack in ["parent", "symlink"] {
        let d = tempdir().unwrap();
        let b = boot(d.path());
        let import = ImportService::new(b.clone());
        let p = d.path().join("retry.md");
        fs::write(&p,"# Chapter\n## Lesson\nThuật toán là một chuỗi hữu hạn các bước có thứ tự để giải quyết vấn đề cụ thể.\n").unwrap();
        let handles = import.register_native_paths(&[p]);
        let (batch, _) = import
            .start_import(
                "start",
                None,
                &StartImportPayload {
                    handle_ids: vec![handles[0].handle_id.clone()],
                    target_mode: "separate".into(),
                    target_folder_id: None,
                    target_topic_id: None,
                    group_title: None,
                },
            )
            .unwrap();
        let job = &batch.job_ids[0];
        b.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_publish BEFORE INSERT ON entities BEGIN SELECT RAISE(ABORT,'qa failure'); END;").unwrap();
        let (failed, _) = import.process_job(job).unwrap();
        assert_eq!(failed.state, "failed");
        let root = b.db.active_root_dir().unwrap();
        let outside = root.join("outside.json");
        let cp: String =
            b.db.lock_writer()
                .unwrap()
                .query_row(
                    "SELECT payload_path FROM import_checkpoints WHERE job_id=?1 AND cp_index=3",
                    [job],
                    |r| r.get(0),
                )
                .unwrap();
        let mut document: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join(cp)).unwrap()).unwrap();
        document["blocks"][0]["raw_text"] = json!("OUTSIDE_INJECTION");
        document["blocks"][0]["normalized_text"] = json!("OUTSIDE_INJECTION");
        let injected = serde_json::to_vec(&document).unwrap();
        fs::write(&outside, &injected).unwrap();
        let hash = {
            use sha2::{Digest, Sha256};
            hex::encode(Sha256::digest(&injected))
        };
        let malicious = if attack == "parent" {
            root.join("checkpoints/../outside.json")
        } else {
            let link = root.join("checkpoints/link.json");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            link
        };
        {
            let c = b.db.lock_writer().unwrap();
            c.execute("UPDATE import_checkpoints SET payload_path=?1,payload_sha256=?2 WHERE job_id=?3 AND cp_index=3",rusqlite::params![malicious.to_str().unwrap(),hash,job]).unwrap();
            c.execute_batch("DROP TRIGGER fail_publish;").unwrap();
        }
        import
            .retry_import_job_prepare("retry", None, job, failed.job_version)
            .unwrap();
        let done = import.process_job(job).unwrap().0;
        assert_eq!(done.state, "completed");
        let detail = LibraryService::new(b.clone())
            .get_topic_detail(None, &done.published_topic_ids[0])
            .unwrap();
        assert!(detail
            .entities
            .iter()
            .all(|e| !e.title.contains("OUTSIDE_INJECTION")));
        assert_eq!(fs::read(outside).unwrap(), injected);
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires KNOWLEDGE_QA_PROTECTED_PDF pointing to the generated encrypted QA fixture"]
fn wave4_encrypted_pdf_reprocess_preserves_password_privacy() {
    let path =
        std::env::var_os("KNOWLEDGE_QA_PROTECTED_PDF").expect("set the encrypted QA fixture path");
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let import = ImportService::new(b.clone());
    let handles = import.register_native_paths(&[std::path::PathBuf::from(path)]);
    let (batch, _) = import
        .start_import(
            "pdf",
            None,
            &StartImportPayload {
                handle_ids: vec![handles[0].handle_id.clone()],
                target_mode: "separate".into(),
                target_folder_id: None,
                target_topic_id: None,
                group_title: None,
            },
        )
        .unwrap();
    let job = &batch.job_ids[0];
    assert_eq!(import.process_job(job).unwrap().0.state, "waiting_password");
    let (done, _) = import
        .submit_pdf_password(job, Some("qa-secret"), false)
        .unwrap();
    assert!(
        matches!(done.state.as_str(), "completed" | "partial"),
        "{:?}",
        done
    );
    assert!(!done.published_topic_ids.is_empty());
    let t = &done.published_topic_ids[0];
    assert_eq!(
        import
            .reprocess_document("missing", None, t, None)
            .unwrap_err()
            .code,
        "PDF_PASSWORD_REQUIRED"
    );
    assert_eq!(
        import
            .reprocess_document_with_password("wrong", None, t, None, Some("wrong"))
            .unwrap_err()
            .code,
        "PDF_PASSWORD_INVALID"
    );
    import
        .reprocess_document_with_password("correct", None, t, None, Some("qa-secret"))
        .unwrap();
    let c = b.db.lock_writer().unwrap();
    let mut stmt = c
        .prepare("SELECT sql FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    let _ = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    for table in [
        "operation_log",
        "event_outbox",
        "review_issues",
        "import_jobs",
    ] {
        let mut st = c.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = st.column_count();
        for row in st
            .query_map([], |r| {
                Ok((0..columns)
                    .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                    .collect::<Vec<_>>()
                    .join("|"))
            })
            .unwrap()
        {
            assert!(
                !row.unwrap().contains("qa-secret"),
                "password persisted in {table}"
            );
        }
    }
}

#[test]
fn wave4_reset_replay_does_not_switch_ai_off_again() {
    use knowledge_desktop_lib::app_services::settings_service::SettingsService;
    use knowledge_desktop_lib::infra::ai::runtime::{AiIntent, LocalAiRuntime};
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let runtime = Arc::new(LocalAiRuntime::new());
    let service = SettingsService::new(b, runtime.clone());
    service.reset_settings("reset", None).unwrap();
    let patch = std::collections::BTreeMap::from([("ai.enabled".to_string(), json!(true))]);
    service.update_settings("enable", None, &patch).unwrap();
    assert_eq!(runtime.intent(), AiIntent::On);
    service.reset_settings("reset", None).unwrap();
    assert_eq!(runtime.intent(), AiIntent::On);
}

#[test]
fn wave4_json_linked_references_round_trip_without_explicit_dependencies() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let (t, _) = lib.create_topic("t", None, "Linked", "", None).unwrap();
    let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T01","question":"Q","options":[{"id":"a","text":"A"},{"id":"b","text":"B"}],"correct_id":"a"})).unwrap();
    let (q, _) = lib
        .create_practice_entity("q", None, &t.id, None, "Question", &q)
        .unwrap();
    let g: TemplatePayload =
        serde_json::from_value(json!({"template_id":"G-T03","question_ref":q.id})).unwrap();
    lib.create_practice_entity("g", None, &t.id, None, "Game", &g)
        .unwrap();
    let p = d.path().join("package.json");
    lib.export_knowledge_json(None, &[t.id], &p).unwrap();
    let mut package: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    for entity in package["topics"][0]["entities"].as_array_mut().unwrap() {
        entity["dependency_ids"] = json!([]);
    }
    fs::write(&p, serde_json::to_vec(&package).unwrap()).unwrap();
    let topic = import_one(&b, "import-linked", &p);
    let detail = lib.get_topic_detail_with_mode(None, &topic, true).unwrap();
    let game = detail
        .entities
        .iter()
        .find(|e| e.template_id.as_deref() == Some("G-T03"))
        .unwrap();
    let target = game.payload["question_ref"].as_str().unwrap();
    assert_ne!(target, q.id);
    assert!(detail.entities.iter().any(|e| e.id == target));
    let count:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM content_dependencies WHERE owner_revision_id=?1 AND target_entity_id=?2 AND dep_kind='linked_item'",rusqlite::params![game.current_revision_id,target],|r|r.get(0)).unwrap();
    assert_eq!(count, 1);
    let out = d.path().join("again.json");
    lib.export_knowledge_json(None, &[topic], &out).unwrap();
    let again = import_one(&b, "again", &out);
    assert_eq!(
        lib.get_topic_detail(None, &again)
            .unwrap()
            .entities
            .iter()
            .filter(|e| e.kind == "game_content")
            .count(),
        1
    );
}

#[test]
fn wave4_self_wrong_is_prioritized_inside_its_knowledge_queue() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let t = seed(&b, d.path());
    let ch = complete_chapter(&b, &t);
    let lib = LibraryService::new(b.clone());
    let l = LearningService::new(b.clone());
    let detail = lib.get_topic_detail_with_mode(None, &t, true).unwrap();
    let lesson = detail.entities.iter().find(|e| e.kind == "lesson").unwrap();
    let ku = detail.entities.iter().find(|e| e.kind == "ku").unwrap();
    let p:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T03","question":"Explain","reference_answer":"Reference","criteria":["Correct"]})).unwrap();
    for n in 0..2 {
        let (q, _) = lib
            .create_practice_entity(
                &format!("q{n}"),
                None,
                &t,
                Some(&lesson.id),
                &format!("Q{n}"),
                &p,
            )
            .unwrap();
        b.db.lock_writer().unwrap().execute("INSERT OR IGNORE INTO content_dependencies(owner_revision_id,target_entity_id,target_revision_id,dep_kind) VALUES (?1,?2,?3,'ku')",rusqlite::params![q.current_revision_id,ku.id,ku.current_revision_id]).unwrap();
    }
    let (s, _) = l
        .start_or_resume_session(
            "qa",
            None,
            "chapter",
            Some(&t),
            Some(&ch),
            "qa",
            "practice",
            Some("Q-T03"),
            Some(2),
            None,
        )
        .unwrap();
    assert_eq!(s.items.len(), 2);
    for (n, item) in s.items.iter().enumerate() {
        l.submit_qa_answer(
            &format!("answer{n}"),
            None,
            &s.id,
            &item.id,
            &json!({"text":"My answer"}),
        )
        .unwrap();
        l.submit_self_assessment(
            &format!("self{n}"),
            None,
            &s.id,
            &item.id,
            if n == 1 { "self_wrong" } else { "self_correct" },
        )
        .unwrap();
    }
    let (next, _) = l
        .start_or_resume_session(
            "qa2",
            None,
            "chapter",
            Some(&t),
            Some(&ch),
            "qa",
            "practice",
            Some("Q-T03"),
            Some(1),
            None,
        )
        .unwrap();
    assert_eq!(next.items[0].entity_id, s.items[1].entity_id);
}

#[test]
fn wave4_completed_legacy_matching_history_keeps_its_already_revealed_content() {
    let (_d, b, l, t) = matching_fixture();
    let (s, _) = l
        .start_or_resume_session(
            "start",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    l.submit_game_action(
        "reveal",
        None,
        &s.id,
        &s.items[0].id,
        &json!({"reveal_answer":true}),
    )
    .unwrap();
    b.db.lock_writer()
        .unwrap()
        .execute(
            "UPDATE session_items SET snapshot_json='{}' WHERE session_id=?1",
            [&s.id],
        )
        .unwrap();
    let (history, _) = l
        .start_or_resume_session(
            "legacy-history",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            Some(&s.id),
        )
        .unwrap();
    assert_eq!(history.status, "completed_full");
    assert_eq!(
        history.items[0].public_payload["pairs"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn wave4_matching_progress_and_attempts_rollback_on_commit_failure() {
    let (_d, b, l, t) = matching_fixture();
    let (s, _) = l
        .start_or_resume_session(
            "start",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    let before_at = matching_elapsed(&b, &s.id, 10_000);
    let generation = b.db.current_meta().unwrap().generation_id;
    let before = matching_store(&b, &s.id);
    let action = matching_pair(&s, "Alpha", "First");
    // This trigger cannot fire during the time-only UPDATE. Its guard proves
    // elapsed time was written inside the transaction before the later failure.
    b.db.lock_writer().unwrap().execute_batch(&format!(
        "CREATE TRIGGER fail_session BEFORE UPDATE OF session_version ON learning_sessions WHEN NEW.id='{}' AND NEW.session_version>OLD.session_version AND NEW.active_duration_ms>=10000 BEGIN SELECT RAISE(ABORT,'qa_after_time_before_version'); END;",s.id
    )).unwrap();
    let failed = l.submit_game_action_checked(
        "fail",
        Some(&generation),
        &s.id,
        &s.items[0].id,
        &action,
        s.lease_id.as_deref(),
        Some(s.session_version),
    );
    assert!(
        failed.is_err(),
        "version failpoint did not observe accumulated time"
    );
    assert!(failed
        .unwrap_err()
        .message_key
        .contains("qa_after_time_before_version"));
    assert_eq!(
        matching_store(&b, &s.id),
        before,
        "time, matching, receipt and events must all roll back"
    );
    b.db.lock_writer()
        .unwrap()
        .execute_batch("DROP TRIGGER fail_session;")
        .unwrap();
    let (saved, events) = l
        .submit_game_action_checked(
            "fail",
            Some(&generation),
            &s.id,
            &s.items[0].id,
            &action,
            s.lease_id.as_deref(),
            Some(s.session_version),
        )
        .unwrap();
    assert_eq!(
        saved.active_duration_ms,
        matching_clock(&b, &saved) - before_at
    );
    assert!(saved.active_duration_ms >= 10_000);
    assert_eq!(saved.session_version, s.session_version + 1);
    assert_eq!(
        saved.items[0].public_payload["matched_pairs"]
            .as_object()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(events.len(), 1);
    let after = matching_store(&b, &s.id);
    assert_eq!(after["attempts"], 0);
    assert_eq!(after["receipts"], 1);
    assert_eq!(
        after["outbox"].as_i64().unwrap(),
        before["outbox"].as_i64().unwrap() + 1
    );
    assert_eq!(
        after["data_revision"].as_i64().unwrap(),
        before["data_revision"].as_i64().unwrap() + 1
    );
    assert_eq!(
        after["event_sequence"].as_i64().unwrap(),
        before["event_sequence"].as_i64().unwrap() + 1
    );
    let receipt: String = b
        .db
        .lock_writer()
        .unwrap()
        .query_row(
            "SELECT response_json FROM operation_log WHERE generation_id=?1 AND request_id='fail'",
            [&generation],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&receipt).unwrap()["active_duration_ms"],
        saved.active_duration_ms
    );
    matching_elapsed(&b, &s.id, 5_000);
    let before_replay = matching_store(&b, &s.id);
    let (replay, events) = l
        .submit_game_action_checked(
            "fail",
            Some(&generation),
            &s.id,
            &s.items[0].id,
            &action,
            s.lease_id.as_deref(),
            Some(s.session_version),
        )
        .unwrap();
    assert!(events.is_empty());
    assert_eq!(replay.session_version, saved.session_version);
    assert_eq!(replay.active_duration_ms, saved.active_duration_ms);
    assert_eq!(matching_store(&b, &s.id), before_replay);
}

// These checks catch elapsed time dropped by an early return, duplicated by a
// replay, or committed separately from matching progress and session metadata.
fn matching_clock(
    b: &AppBootstrap,
    snapshot: &knowledge_desktop_lib::app_services::learning_service::SessionSnapshot,
) -> i64 {
    let (duration, last): (i64, i64) =
        b.db.lock_writer()
            .unwrap()
            .query_row(
                "SELECT active_duration_ms,last_interaction_at FROM learning_sessions WHERE id=?1",
                [&snapshot.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
    assert_eq!(
        duration, snapshot.active_duration_ms,
        "SQLite and returned snapshot disagree"
    );
    last
}

fn matching_elapsed(b: &AppBootstrap, session: &str, elapsed_ms: i64) -> i64 {
    let last = chrono::Utc::now().timestamp_millis() - elapsed_ms;
    b.db.lock_writer()
        .unwrap()
        .execute(
            "UPDATE learning_sessions SET last_interaction_at=?1 WHERE id=?2",
            rusqlite::params![last, session],
        )
        .unwrap();
    last
}

fn matching_pair(
    snapshot: &knowledge_desktop_lib::app_services::learning_service::SessionSnapshot,
    left: &str,
    right: &str,
) -> serde_json::Value {
    let payload = &snapshot.items[0].public_payload;
    let left = payload["left_items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["text"] == left)
        .unwrap();
    let right = payload["right_items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["text"] == right)
        .unwrap();
    json!({"match_pair":{"left_id":left["id"],"right_id":right["id"]}})
}

fn matching_store(b: &AppBootstrap, session: &str) -> serde_json::Value {
    let meta = b.db.current_meta().unwrap();
    let c = b.db.lock_writer().unwrap();
    let session_state = c.query_row(
        "SELECT active_duration_ms,last_interaction_at,session_version,lease_id,status FROM learning_sessions WHERE id=?1",
        [session], |r| Ok(json!([r.get::<_,i64>(0)?, r.get::<_,i64>(1)?, r.get::<_,i64>(2)?, r.get::<_,Option<String>>(3)?, r.get::<_,String>(4)?])),
    ).unwrap();
    let mut st = c.prepare("SELECT snapshot_json,phase,assisted,first_outcome,latest_outcome FROM session_items WHERE session_id=?1 ORDER BY ordinal").unwrap();
    let items = st
        .query_map([session], |r| {
            Ok(json!([
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?
            ]))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let attempts: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM practice_attempts WHERE session_id=?1",
            [session],
            |r| r.get(0),
        )
        .unwrap();
    let receipts: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM operation_log WHERE command='submit_game_action'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let outbox: i64 = c
        .query_row("SELECT COUNT(*) FROM event_outbox", [], |r| r.get(0))
        .unwrap();
    json!({"session":session_state,"items":items,"attempts":attempts,"receipts":receipts,"outbox":outbox,"data_revision":meta.data_revision,"event_sequence":meta.event_sequence})
}

#[test]
fn wave4_matching_partial_and_final_preserve_elapsed_time() {
    let (_d, b, l, t) = matching_fixture();
    let (s, _) = l
        .start_or_resume_session(
            "time-start",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    let before = matching_elapsed(&b, &s.id, 10_000);
    let (partial, _) = l
        .submit_game_action_checked(
            "time-partial",
            None,
            &s.id,
            &s.items[0].id,
            &matching_pair(&s, "Alpha", "First"),
            s.lease_id.as_deref(),
            Some(s.session_version),
        )
        .unwrap();
    let after = matching_clock(&b, &partial);
    assert!(
        partial.active_duration_ms >= 10_000,
        "partial lost 10 seconds: {}",
        partial.active_duration_ms
    );
    assert_eq!(partial.active_duration_ms, after - before);
    assert_eq!(partial.items[0].phase, "front");
    assert_eq!(matching_store(&b, &s.id)["attempts"], 0);
    let before_final = matching_elapsed(&b, &s.id, 7_000);
    let (done, _) = l
        .submit_game_action_checked(
            "time-final",
            None,
            &s.id,
            &s.items[0].id,
            &matching_pair(&partial, "Beta", "Second"),
            partial.lease_id.as_deref(),
            Some(partial.session_version),
        )
        .unwrap();
    let final_at = matching_clock(&b, &done);
    assert_eq!(
        done.active_duration_ms,
        partial.active_duration_ms + final_at - before_final
    );
    assert!(done.active_duration_ms >= 17_000);
    assert_eq!(done.status, "completed_full");
    assert_eq!(done.items[0].latest_outcome.as_deref(), Some("correct"));
    assert_eq!(matching_store(&b, &s.id)["attempts"], 1);
    let reloaded = LearningService::new(b.clone())
        .start_or_resume_session(
            "time-history",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            Some(&s.id),
        )
        .unwrap()
        .0;
    matching_clock(&b, &reloaded);
    assert_eq!(reloaded.active_duration_ms, done.active_duration_ms);
    assert_eq!(reloaded.id, done.id);

    // Wrong submissions already bill time; the new partial path must agree.
    let (_other, control, learning, topic) = matching_fixture();
    let (s, _) = learning
        .start_or_resume_session(
            "control-start",
            None,
            "topic",
            Some(&topic),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    let before = matching_elapsed(&control, &s.id, 10_000);
    let (wrong, _) = learning
        .submit_game_action_checked(
            "control-wrong",
            None,
            &s.id,
            &s.items[0].id,
            &json!({"pairs":{}}),
            s.lease_id.as_deref(),
            Some(s.session_version),
        )
        .unwrap();
    assert_eq!(
        wrong.active_duration_ms,
        matching_clock(&control, &wrong) - before
    );
    assert!(wrong.active_duration_ms >= 10_000);
}

#[test]
fn wave4_matching_partial_time_is_capped_and_nonnegative() {
    for (elapsed, expected_delta) in [(420_000, 300_000), (-86_400_000, 0)] {
        let (_d, b, l, t) = matching_fixture();
        let (s, _) = l
            .start_or_resume_session(
                "policy-start",
                None,
                "topic",
                Some(&t),
                None,
                "game",
                "practice",
                Some("G-T01"),
                None,
                None,
            )
            .unwrap();
        b.db.lock_writer()
            .unwrap()
            .execute(
                "UPDATE learning_sessions SET active_duration_ms=1234 WHERE id=?1",
                [&s.id],
            )
            .unwrap();
        matching_elapsed(&b, &s.id, elapsed);
        let (partial, _) = l
            .submit_game_action_checked(
                "policy-pair",
                None,
                &s.id,
                &s.items[0].id,
                &matching_pair(&s, "Alpha", "First"),
                s.lease_id.as_deref(),
                Some(s.session_version),
            )
            .unwrap();
        matching_clock(&b, &partial);
        assert_eq!(
            partial.active_duration_ms,
            1234 + expected_delta,
            "elapsed={elapsed}"
        );
    }
}

#[test]
fn wave4_matching_partial_time_survives_pause_resume() {
    let (_d, b, l, t) = matching_fixture();
    let (s, _) = l
        .start_or_resume_session(
            "pause-time-start",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            None,
        )
        .unwrap();
    matching_elapsed(&b, &s.id, 10_000);
    let (partial, _) = l
        .submit_game_action_checked(
            "pause-time-pair",
            None,
            &s.id,
            &s.items[0].id,
            &matching_pair(&s, "Alpha", "First"),
            s.lease_id.as_deref(),
            Some(s.session_version),
        )
        .unwrap();
    assert!(partial.active_duration_ms >= 10_000);
    matching_clock(&b, &partial);
    let (paused, _) = l
        .finish_or_pause_session_checked(
            "pause-time",
            None,
            &s.id,
            false,
            0,
            partial.lease_id.as_deref(),
            Some(partial.session_version),
        )
        .unwrap();
    matching_clock(&b, &paused);
    assert_eq!(paused.active_duration_ms, partial.active_duration_ms);
    matching_elapsed(&b, &s.id, 600_000);
    let reloaded = LearningService::new(b.clone());
    let (resumed, _) = reloaded
        .start_or_resume_session(
            "resume-time",
            None,
            "topic",
            Some(&t),
            None,
            "game",
            "practice",
            Some("G-T01"),
            None,
            Some(&s.id),
        )
        .unwrap();
    matching_clock(&b, &resumed);
    assert_eq!(resumed.id, s.id);
    assert_eq!(
        resumed.active_duration_ms, partial.active_duration_ms,
        "paused time must not be billed"
    );
    assert_eq!(
        resumed.items[0].public_payload["matched_pairs"],
        partial.items[0].public_payload["matched_pairs"]
    );
    let before = matching_elapsed(&b, &s.id, 7_000);
    let (done, _) = reloaded
        .submit_game_action_checked(
            "resume-time-final",
            None,
            &s.id,
            &s.items[0].id,
            &matching_pair(&resumed, "Beta", "Second"),
            resumed.lease_id.as_deref(),
            Some(resumed.session_version),
        )
        .unwrap();
    assert_eq!(
        done.active_duration_ms,
        resumed.active_duration_ms + matching_clock(&b, &done) - before
    );
    assert_eq!(done.status, "completed_full");
}

#[test]
fn wave5_ku_dismiss_restores_gate_after_all_blocking_issues() {
    let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());complete_chapter(&b,&t);
    let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());
    let ku=lib.get_topic_detail_with_mode(None,&t,true).unwrap().entities.into_iter().find(|e|e.kind=="ku").unwrap();
    let (a,_)=l.report_content_issue("w5-ku-a",None,&ku.id,"incorrect","",None,None,false).unwrap();
    let (z,_)=l.report_content_issue("w5-ku-z",None,&ku.id,"knowledge_wrong","",None,None,false).unwrap();
    lib.resolve_or_dismiss_issue("w5-dismiss-a",None,&a,"dismiss").unwrap();
    let status=||b.db.lock_writer().unwrap().query_row("SELECT status FROM entities WHERE id=?1",[&ku.id],|r|r.get::<_,String>(0)).unwrap();
    assert_eq!(status(),"suspended");lib.resolve_or_dismiss_issue("w5-dismiss-z",None,&z,"dismiss").unwrap();assert_eq!(status(),"valid");
    assert!(lib.get_topic_detail(None,&t).unwrap().entities.iter().filter(|e|e.kind=="flashcard").any(|e|e.payload.get("answer").is_some()||e.payload.get("definition").is_some()));
}

#[test]
fn wave5_source_parent_symlink_keeps_regular_file_importable() {
    let d=tempdir().unwrap();let b=boot(d.path());let real=d.path().join("real");fs::create_dir(&real).unwrap();let link=d.path().join("linked");std::os::unix::fs::symlink(&real,&link).unwrap();fs::write(real.join("source.md"),"Regular source").unwrap();
    let store=b.blobs.read().unwrap();assert!(store.stage_external_file(&link.join("source.md")).is_ok());
    std::os::unix::fs::symlink(real.join("source.md"),real.join("file-link.md")).unwrap();assert!(store.stage_external_file(&real.join("file-link.md")).is_err());
}

#[test]
fn wave5_import_existing_preserves_old_practice_scope() {
    let (_d,b,l,t)=matching_fixture();let lib=LibraryService::new(b.clone());
    let (s,_)=l.start_or_resume_session("w5-old-game",None,"topic",Some(&t),None,"game","practice",Some("G-T01"),None,None).unwrap();
    l.finish_or_pause_session("w5-old-pause",None,&s.id,false,0).unwrap();
    let d=tempdir().unwrap();let p=d.path().join("chapter.md");fs::write(&p,"# Chương mới\n## Bài mới\nThuật toán là một chuỗi hữu hạn các bước có thứ tự để giải quyết vấn đề cụ thể.\n").unwrap();let import=ImportService::new(b.clone());let handles=import.register_native_paths(&[p]);
    let (batch,_)=import.start_import("w5-merge",None,&StartImportPayload{handle_ids:vec![handles[0].handle_id.clone()],target_mode:"existing".into(),target_folder_id:None,target_topic_id:Some(t.clone()),group_title:None}).unwrap();
    let done=import.process_job(&batch.job_ids[0]).unwrap().0;assert!(matches!(done.state.as_str(),"completed"|"partial"));
    let detail=lib.get_topic_detail_with_mode(None,&t,true).unwrap();let chapter=detail.entities.iter().find(|e|e.kind=="chapter").unwrap();let game=detail.entities.iter().find(|e|e.id==s.items[0].entity_id).unwrap();assert_eq!(game.parent_id.as_deref(),Some(chapter.id.as_str()));
    assert!(l.start_or_resume_session("w5-old-locked",None,"topic",Some(&t),None,"game","practice",Some("G-T01"),None,Some(&s.id)).is_err());
    complete_chapter(&b,&t);let resumed=l.start_or_resume_session("w5-old-resume",None,"topic",Some(&t),None,"game","practice",Some("G-T01"),None,Some(&s.id)).unwrap().0;assert_eq!(resumed.id,s.id);assert_eq!(resumed.items[0].revision_id,s.items[0].revision_id);
}

#[test]
fn wave5_flashcard_mutations_advance_revision_without_replay_effects() {
    let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let ch=complete_chapter(&b,&t);let l=LearningService::new(b.clone());
    let(s,_)=l.start_or_resume_session("w5-fc",None,"chapter",Some(&t),Some(&ch),"flashcard","new",None,Some(2),None).unwrap();
    let before=b.db.current_meta().unwrap();let(marked,events)=l.mark_item_assisted("w5-assist",None,&s.id,&s.items[0].id).unwrap();assert!(marked);assert!(!events.is_empty());assert!(b.db.current_meta().unwrap().data_revision>before.data_revision);
    let before=b.db.current_meta().unwrap();l.reveal_flashcard("w5-reveal",None,&s.id,&s.items[0].id).unwrap();assert!(b.db.current_meta().unwrap().data_revision>before.data_revision);
    let before=b.db.current_meta().unwrap();let(_,events)=l.grade_flashcard("w5-grade",None,&s.id,&s.items[0].id,3).unwrap();assert!(events.iter().any(|e|e.event_type=="learning.session_changed"));assert!(b.db.current_meta().unwrap().data_revision>before.data_revision);
    let before=b.db.current_meta().unwrap();assert!(l.grade_flashcard("w5-grade",None,&s.id,&s.items[0].id,3).unwrap().1.is_empty());assert_eq!(before.data_revision,b.db.current_meta().unwrap().data_revision);
}

#[test]
fn wave5_report_skip_includes_game_feedback_and_session_event() {
    let(_d,b,l,t)=matching_fixture();let(s,_)=l.start_or_resume_session("w5-game",None,"topic",Some(&t),None,"game","practice",Some("G-T01"),None,None).unwrap();l.submit_game_action("w5-wrong",None,&s.id,&s.items[0].id,&json!({"pairs":{}})).unwrap();
    let(_,events)=l.report_content_issue("w5-skip",None,&s.items[0].entity_id,"typo","",Some(&s.id),Some(&s.items[0].id),true).unwrap();
    let phase:String=b.db.lock_writer().unwrap().query_row("SELECT phase FROM session_items WHERE id=?1",[&s.items[0].id],|r|r.get(0)).unwrap();assert_eq!(phase,"skipped");assert!(events.iter().any(|e|e.event_type=="learning.session_changed"));
}

#[test]
fn wave5_eligibility_is_authoritative_in_public_and_editor_views() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let lib=LibraryService::new(b.clone());
 for editor in [false,true] {let p=serde_json::to_value(lib.get_topic_detail_with_mode(None,&t,editor).unwrap()).unwrap();for e in p["entities"].as_array().unwrap().iter().filter(|e|matches!(e["kind"].as_str(),Some("flashcard"|"question"|"game_content"))) {assert_eq!(e["practice_eligible"],false);}}
 complete_chapter(&b,&t);let p=serde_json::to_value(lib.get_topic_detail(None,&t).unwrap()).unwrap();assert!(p["entities"].as_array().unwrap().iter().any(|e|e["practice_eligible"]==true));
}

#[test]
fn wave5_delete_confirmation_is_bound_to_its_impact_generation() {
 use knowledge_desktop_lib::app_services::settings_service::SettingsService;use knowledge_desktop_lib::infra::ai::runtime::LocalAiRuntime;
 let d=tempdir().unwrap();let b=boot(d.path());let svc=SettingsService::new(b.clone(),Arc::new(LocalAiRuntime::new()));
 let old=svc.get_delete_knowledge_impact(None).unwrap().generation_id;svc.delete_all_knowledge_transition_checked("XÓA",&old).unwrap();let topic=seed(&b,d.path());let current=b.db.current_meta().unwrap();
 let error=svc.delete_all_knowledge_transition_checked("XÓA",&old).unwrap_err();assert_eq!(error.code,"STALE_GENERATION");assert_eq!(current.generation_id,b.db.current_meta().unwrap().generation_id);assert!(LibraryService::new(b.clone()).get_topic_detail(None,&topic).is_ok());
}

#[test]
fn wave5_summary_proposal_invalidates_only_its_chapter_completion() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let ch=complete_chapter(&b,&t);let lib=LibraryService::new(b.clone());let summary=lib.get_topic_detail_with_mode(None,&t,true).unwrap().entities.into_iter().find(|e|e.kind=="summary").unwrap();
 let mut payload=summary.payload.clone();payload["title"]=json!("Tổng kết mới");b.db.lock_writer().unwrap().execute("INSERT INTO review_issues(id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,state,proposed_payload_json,created_at,updated_at) VALUES ('w5-proposal',?1,?2,?3,'proposal','source_update','Update','','open',?4,0,0)",rusqlite::params![t,summary.id,summary.current_revision_id,payload.to_string()]).unwrap();
 lib.resolve_or_dismiss_issue("w5-apply",None,"w5-proposal","apply").unwrap();let completed:Option<i64>=b.db.lock_writer().unwrap().query_row("SELECT summary_completed_at FROM chapter_progress WHERE chapter_id=?1",[ch],|r|r.get(0)).unwrap();assert!(completed.is_none());
}

#[test]
fn wave5_restore_resynchronizes_ai_runtime_intent() {
 use knowledge_desktop_lib::app_services::settings_service::SettingsService;use knowledge_desktop_lib::infra::ai::runtime::{LocalAiRuntime,AiIntent};
 let d=tempdir().unwrap();let b=boot(d.path());let rt=Arc::new(LocalAiRuntime::new());let svc=SettingsService::new(b.clone(),rt.clone());let backup=d.path().join("backup.zip");svc.start_backup(&backup,"manual",false).unwrap();svc.update_settings("w5-ai-on",None,&std::collections::BTreeMap::from([("ai.enabled".to_string(),json!(true))])).unwrap();assert_eq!(rt.intent(),AiIntent::On);svc.restore_backup_transition(&backup).unwrap();assert_eq!(rt.intent(),AiIntent::Off);
}

fn bank_id(item: &knowledge_desktop_lib::app_services::learning_service::SessionItemView, text:&str, occurrence:usize) -> serde_json::Value {
    item.public_payload["word_bank"].as_array().unwrap().iter().filter(|v|v["text"]==text).nth(occurrence).unwrap()["id"].clone()
}

#[test]
fn wave5_cloze_custom_bank_reveal_maps_only_real_token_ids() {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("w5-cloze-topic",None,"Cloze","",None).unwrap();
 let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T04","text":"Dùng {{blank:b1}}.","blanks":[{"id":"b1","accepted_answers":["Prompt","prompt"]}]})).unwrap();let(q,_)=lib.create_practice_entity("w5-cloze-q",None,&t.id,None,"Cloze Q",&q).unwrap();
 let g:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":q.id,"word_bank":[{"id":"custom-prompt","text":"prompt"}],"reuse_policy":"single_use"})).unwrap();lib.create_practice_entity("w5-cloze-game",None,&t.id,None,"Cloze game",&g).unwrap();
 let(s,_)=l.start_or_resume_session("w5-cloze-start",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();let(out,_)=l.submit_game_action("w5-cloze-reveal",None,&s.id,&s.items[0].id,&json!({"reveal_answer":true})).unwrap();
 assert_eq!(out.items[0].public_payload["mapping"]["b1"],bank_id(&s.items[0],"prompt",0));assert_eq!(out.items[0].latest_outcome.as_deref(),Some("assisted"));
}

#[test]
fn wave5_cloze_single_use_finds_complete_assignment_and_rejects_impossible_bank() {
 for (reusable,impossible) in [(false,false),(true,false),(false,true)] {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("w5-bank-t",None,"Bank","",None).unwrap();
 let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T04","text":"{{blank:b1}} + {{blank:b2}}","blanks":[{"id":"b1","accepted_answers":["A","B"]},{"id":"b2","accepted_answers":["A"]}]})).unwrap();let(q,_)=lib.create_practice_entity("w5-bank-q",None,&t.id,None,"Question",&q).unwrap();
 let g:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":q.id,"word_bank":if impossible {json!([{"id":"a","text":"A"}])}else{json!([{"id":"a","text":"A"},{"id":"b","text":"B"}])},"reuse_policy":if reusable {"reusable"}else{"single_use"}})).unwrap();let created=lib.create_practice_entity("w5-bank-g",None,&t.id,None,"Game",&g);
 if impossible {assert_eq!(created.unwrap_err().code,"CONTENT_INVALID");let count:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM learning_sessions",[],|r|r.get(0)).unwrap();assert_eq!(count,0);assert_eq!(lib.get_topic_detail_with_mode(None,&t.id,true).unwrap().entities.len(),1);continue;}created.unwrap();
 let started=l.start_or_resume_session("w5-bank-start",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None);
 let(s,_)=started.unwrap();let(out,_)=l.submit_game_action("w5-bank-answer",None,&s.id,&s.items[0].id,&json!({"assignments":{"b1":bank_id(&s.items[0],"B",0),"b2":bank_id(&s.items[0],"A",0)}})).unwrap();assert_eq!(out.status,"completed_full");assert_eq!(out.items[0].public_payload["mapping"]["b2"],bank_id(&s.items[0],"A",0));if !reusable {assert_eq!(out.items[0].public_payload["mapping"]["b1"],bank_id(&s.items[0],"B",0));}
 }
}

#[test]
fn wave6_ku_json_roundtrip_preserves_statement_and_issue_recovery() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let lib=LibraryService::new(b.clone());
 let detail=lib.get_topic_detail_with_mode(None,&t,true).unwrap();let original=detail.entities.iter().find(|e|e.kind=="ku").unwrap();let statement=original.payload["statement"].as_str().unwrap().to_string();
 let file=d.path().join("roundtrip.json");lib.export_knowledge_json(None,&[t],&file).unwrap();
 let raw:serde_json::Value=serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();assert_eq!(raw["schema_version"],2);let node=raw["topics"][0]["entities"].as_array().unwrap().iter().find(|x|x["kind"]=="ku").unwrap();assert_eq!(node["title"],statement);
 let imported=import_one(&b,"w6-json",&file);complete_chapter(&b,&imported);let ku=lib.get_topic_detail_with_mode(None,&imported,true).unwrap().entities.into_iter().find(|e|e.kind=="ku").unwrap();assert_eq!(ku.payload["statement"],statement);
 let learn=LearningService::new(b.clone());let(issue,_)=learn.report_content_issue("w6-ku-report",None,&ku.id,"incorrect","",None,None,false).unwrap();lib.resolve_or_dismiss_issue("w6-ku-dismiss",None,&issue,"dismiss").unwrap();assert_eq!(lib.get_topic_detail_with_mode(None,&imported,true).unwrap().entities.into_iter().find(|e|e.id==ku.id).unwrap().status,"valid");
 let missing:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM content_dependencies d LEFT JOIN entities e ON e.id=d.target_entity_id WHERE e.id IS NULL",[],|r|r.get(0)).unwrap();assert_eq!(missing,0);
}

#[test]
fn wave6_empty_ku_package_fails_without_publishing_knowledge() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let lib=LibraryService::new(b.clone());let path=d.path().join("bad-ku.json");lib.export_knowledge_json(None,&[t],&path).unwrap();
 let mut raw:serde_json::Value=serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();for e in raw["topics"][0]["entities"].as_array_mut().unwrap(){if e["kind"]=="ku"{e["title"]=json!("");}}fs::write(&path,raw.to_string()).unwrap();
 let counts=||{let c=b.db.lock_writer().unwrap();["topics","entities","content_revisions","content_dependencies"].map(|table|c.query_row(&format!("SELECT COUNT(*) FROM {table}"),[],|r|r.get::<_,i64>(0)).unwrap())};let before=counts();
 let import=ImportService::new(b.clone());let h=import.register_native_paths(&[path]);let(batch,_)=import.start_import("w6-bad-json",None,&StartImportPayload{handle_ids:vec![h[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();let job=import.process_job(&batch.job_ids[0]).unwrap().0;
 assert_eq!(job.state,"failed");assert_eq!(job.error_code.as_deref(),Some("INVALID_PACKAGE"));assert_eq!(counts(),before);
}

#[test]
fn wave6_manual_cloze_fts_is_safe_after_create_publish_apply_and_copy() {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let(t,_)=lib.create_topic("w6-t",None,"Cloze topic","",None).unwrap();
 for (i,raw,title) in [
 (0,json!({"template_id":"Q-T04","text":"A {{blank:b1}}.","blanks":[{"id":"b1","accepted_answers":["Photosynthesis"]}]}),"Điền từ: Photosynthesis"),
 (1,json!({"template_id":"F-T03","text":"A {{blank:b1}}.","blanks":[{"id":"b1","answer":"Photosynthesis"}],"mapping":{"b1":"Photosynthesis"}}),"Điền khuyết: Photosynthesis"),
 (2,json!({"template_id":"G-T04","sentence":"A {{blank:b1}}.","blanks":["b1"],"word_bank":[{"id":"t1","text":"Photosynthesis"}],"mapping":{"b1":"t1"},"reuse_policy":"single_use"}),"Hoàn thiện: Photosynthesis")]{
 let payload:TemplatePayload=serde_json::from_value(raw.clone()).unwrap();let(e,_)=lib.create_practice_entity(&format!("w6-c-{i}"),None,&t.id,None,title,&payload).unwrap();
 assert!(lib.search(None,"Photosynthesis",20).unwrap().is_empty(),"create leaked {i}");
 lib.publish_content_revision(&format!("w6-p-{i}"),None,&e.id,title,&payload).unwrap();assert!(lib.search(None,"Photosynthesis",20).unwrap().is_empty(),"publish leaked {i}");
 let revision=lib.get_topic_detail_with_mode(None,&t.id,true).unwrap().entities.into_iter().find(|x|x.id==e.id).unwrap().current_revision_id.unwrap();let issue=format!("w6-proposal-{i}");
 b.db.lock_writer().unwrap().execute("INSERT INTO review_issues(id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,state,proposed_payload_json,created_at,updated_at) VALUES (?1,?2,?3,?4,'proposal','source_update','Update','','open',?5,0,0)",rusqlite::params![issue,t.id,e.id,revision,raw.to_string()]).unwrap();
 lib.resolve_or_dismiss_issue(&format!("w6-a-{i}"),None,&issue,"apply").unwrap();assert!(lib.search(None,"Photosynthesis",20).unwrap().is_empty(),"apply leaked {i}");
 }
 let(copy,_)=lib.duplicate_topic("w6-copy",None,&t.id,None,None).unwrap();assert!(lib.search(None,"Photosynthesis",20).unwrap().is_empty());assert_eq!(copy.entities.iter().filter(|x|matches!(x.kind.as_str(),"question"|"flashcard"|"game_content")).count(),3);
 assert!(lib.get_topic_detail_with_mode(None,&t.id,true).unwrap().entities.iter().any(|e|e.title=="Điền từ: Photosynthesis"));
 assert!(lib.search(None,"Luyện tập",20).unwrap().iter().any(|h|h.topic_id==t.id));
}

#[test]
fn wave6_docx_source_table_is_rendered_once() {
 use std::io::Write;
 let d=tempdir().unwrap();let b=boot(d.path());let file=d.path().join("table.docx");let mut z=zip::ZipWriter::new(fs::File::create(&file).unwrap());z.start_file("word/document.xml",zip::write::SimpleFileOptions::default()).unwrap();z.write_all(br#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Before table</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>HeaderUnique</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>CellUnique</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>After table</w:t></w:r></w:p></w:body></w:document>"#).unwrap();z.finish().unwrap();
 let t=import_one(&b,"w6-docx",&file);let lib=LibraryService::new(b);let source=lib.get_topic_detail(None,&t).unwrap().sources[0].id.clone();let text=lib.render_source_page(None,&source,1,100.0,None).unwrap().text_content.unwrap();assert_eq!(text.matches("HeaderUnique").count(),1);assert_eq!(text.matches("CellUnique").count(),1);assert!(text.find("Before table")<text.find("HeaderUnique"));assert!(text.find("CellUnique")<text.find("After table"));
}

#[test]
fn wave6_reprocess_and_issue_resolution_reject_deleted_topic() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let lib=LibraryService::new(b.clone());let learn=LearningService::new(b.clone());let ku=lib.get_topic_detail_with_mode(None,&t,true).unwrap().entities.into_iter().find(|e|e.kind=="ku").unwrap();let(issue,_)=learn.report_content_issue("w6-del-report",None,&ku.id,"incorrect","",None,None,false).unwrap();
 // Preserve source linkage to exercise deleted-topic validation rather than missing-file failure.
 b.db.lock_writer().unwrap().execute("UPDATE topics SET deleted_at=1 WHERE id=?1",[&t]).unwrap();let before=b.db.current_meta().unwrap();
 let error=ImportService::new(b.clone()).reprocess_document("w6-reprocess-deleted",None,&t,None).unwrap_err();assert_eq!(error.code,"CONTENT_NOT_FOUND");
 let error=lib.resolve_or_dismiss_issue("w6-dismiss-deleted",None,&issue,"dismiss").unwrap_err();assert_eq!(error.code,"CONTENT_NOT_FOUND");assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
}

#[test]
fn wave6_markdown_source_view_is_bounded() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let lib=LibraryService::new(b.clone());let source=lib.get_topic_detail(None,&t).unwrap().sources[0].id.clone();let sha:String=b.db.lock_writer().unwrap().query_row("SELECT blob_sha256 FROM document_versions WHERE id=?1",[&source],|r|r.get(0)).unwrap();let path=b.blobs.read().unwrap().resolve_blob_path(&sha).unwrap();fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(64*1024*1024+1).unwrap();
 let rendered=lib.render_source_page(None,&source,1,100.0,None);assert!(rendered.is_err(),"source over 64MiB was accepted");assert_eq!(rendered.err().unwrap().code,"SOURCE_RENDER_FAILED");
}

#[test]
fn wave6_completion_grades_equal_visible_tokens_without_relaxing_reuse() {
 for (reusable,assignments,expected) in [
 (false,json!({"b1":"t2","b2":"t1"}),true),
 (false,json!({"b1":"t1","b2":"t1"}),false),
 (true,json!({"b1":"t1","b2":"t1"}),true),
 (false,json!({"b1":"Prompt","b2":"t1"}),false),
 (false,json!({"b1":"t3","b2":"t1"}),false)] {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let learn=LearningService::new(b.clone());let(t,_)=lib.create_topic("w6-g-t",None,"Complete","",None).unwrap();
 let p:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","sentence":"{{blank:b1}} and {{blank:b2}}","blanks":["b1","b2"],"word_bank":[{"id":"t1","text":"Prompt"},{"id":"t2","text":"Prompt"},{"id":"t3","text":"prompt"}],"mapping":{"b1":"t1","b2":"t2"},"reuse_policy":if reusable{"reusable"}else{"single_use"}})).unwrap();lib.create_practice_entity("w6-g-e",None,&t.id,None,"Complete",&p).unwrap();
 let(s,_)=learn.start_or_resume_session("w6-g-s",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();let mut public=assignments.clone();
 for v in public.as_object_mut().unwrap().values_mut() { *v=match v.as_str().unwrap() {"t1"=>bank_id(&s.items[0],"Prompt",0),"t2"=>bank_id(&s.items[0],"Prompt",1),"t3"=>bank_id(&s.items[0],"prompt",0),_=>v.clone()}; }
 let result=learn.submit_game_action("w6-g-answer",None,&s.id,&s.items[0].id,&json!({"assignments":public})); if assignments["b1"]=="Prompt" {assert_eq!(result.unwrap_err().code,"INVALID_INPUT");continue;} let(out,_)=result.unwrap();assert_eq!(out.items[0].latest_outcome.as_deref(),Some(if expected{"correct"}else{"wrong"}),"reuse={reusable}");
 }
}
#[test]
fn wave6_linked_cloze_rejects_answer_text_that_is_not_a_bank_token_id() {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let learn=LearningService::new(b.clone());let(t,_)=lib.create_topic("w6-glt",None,"Linked","",None).unwrap();
 let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T04","text":"{{blank:b1}}","blanks":[{"id":"b1","accepted_answers":["Prompt"]}]})).unwrap();let(q,_)=lib.create_practice_entity("w6-glq",None,&t.id,None,"Question",&q).unwrap();
 let p:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":q.id,"word_bank":[{"id":"t1","text":"Prompt"}]})).unwrap();lib.create_practice_entity("w6-glg",None,&t.id,None,"Game",&p).unwrap();let(s,_)=learn.start_or_resume_session("w6-gls",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();
 let err=learn.submit_game_action("w6-glfake",None,&s.id,&s.items[0].id,&json!({"assignments":{"b1":"Prompt"}})).unwrap_err();assert_eq!(err.code,"INVALID_INPUT");
 let(out,_)=learn.submit_game_action("w6-glreal",None,&s.id,&s.items[0].id,&json!({"assignments":{"b1":bank_id(&s.items[0],"Prompt",0)}})).unwrap();assert_eq!(out.status,"completed_full");
}
#[test]
fn wave6_shortcuts_require_a_main_key_and_cannot_bypass_reserved_names() {
 use knowledge_desktop_lib::domain::settings_policy::validate_shortcut_binding;
 let existing=std::collections::HashMap::new();
 for keys in ["meta Q","mEtA Q","⌘+Q","⌘ ⇧","Ctrl","⌘ K L"] {assert!(validate_shortcut_binding("nav.search",keys,&existing).is_err(),"accepted {keys}");}
 for keys in ["⌘ ⇧ K","cTrL aLt K"]{assert!(validate_shortcut_binding("nav.search",keys,&existing).is_ok(),"rejected {keys}");}
}
#[test]
fn wave6_quote_write_rollback_preserves_the_durable_session() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let ch=complete_chapter(&b,&t);let learn=LearningService::new(b.clone());let(s,_)=learn.start_or_resume_session("w6-quote-start",None,"chapter",Some(&t),Some(&ch),"flashcard","new",None,Some(1),None).unwrap();
 b.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_quote_meta BEFORE UPDATE ON db_meta BEGIN SELECT RAISE(ABORT,'quote rollback'); END;").unwrap();assert_eq!(learn.reveal_flashcard("w6-quote-fail",None,&s.id,&s.items[0].id).unwrap_err().code,"COMMIT_FAILED");
 let row:(String,String)=b.db.lock_writer().unwrap().query_row("SELECT phase,snapshot_json FROM session_items WHERE id=?1",[&s.items[0].id],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();assert_eq!(row.0,"front");assert!(serde_json::from_str::<serde_json::Value>(&row.1).unwrap().get("quote").is_none());
 b.db.lock_writer().unwrap().execute_batch("DROP TRIGGER fail_quote_meta;").unwrap();let(fresh,_)=learn.reveal_flashcard("w6-quote-good",None,&s.id,&s.items[0].id).unwrap();assert!(fresh.items[0].quote.is_some());
}

#[test]
fn wave6_finish_receipt_replay_bills_the_segment_once_despite_old_version() {
 let(_d,b,l,t)=matching_fixture();let(s,_)=l.start_or_resume_session("w6-finish-s",None,"topic",Some(&t),None,"game","practice",Some("G-T01"),None,None).unwrap();let generation=b.db.current_meta().unwrap().generation_id;
 let(done,events)=l.finish_or_pause_session_checked("w6-finish-once",Some(&generation),&s.id,true,5000,s.lease_id.as_deref(),Some(s.session_version)).unwrap();assert_eq!(done.active_duration_ms,5000);assert!(!events.is_empty());let before=b.db.current_meta().unwrap();
 let(replay,events)=l.finish_or_pause_session_checked("w6-finish-once",Some(&generation),&s.id,true,5000,s.lease_id.as_deref(),Some(s.session_version)).unwrap();assert_eq!(replay.active_duration_ms,5000);assert!(events.is_empty());assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
}

#[test]
fn wave6_review_linked_reusable_completion_preserves_effective_policy() {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let learn=LearningService::new(b.clone());let(t,_)=lib.create_topic("w6-link-policy-t",None,"Reusable linked","",None).unwrap();
 let p:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","sentence":"{{blank:b1}} {{blank:b2}}","blanks":["b1","b2"],"word_bank":[{"id":"one","text":"Same"}],"mapping":{"b1":"one","b2":"one"},"reuse_policy":"reusable"})).unwrap();let(src,_)=lib.create_practice_entity("w6-link-policy-src",None,&t.id,None,"Source",&p).unwrap();
 let linked:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":src.id})).unwrap();let(target,_)=lib.create_practice_entity("w6-link-policy-target",None,&t.id,None,"Linked",&linked).unwrap();let(s,_)=learn.start_or_resume_session("w6-link-policy-session",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();
 let item=s.items.iter().find(|i|i.entity_id==target.id).unwrap();assert_eq!(item.public_payload.get("reuse_policy").and_then(|v|v.as_str()),Some("reusable"));
 for (index,item) in s.items.iter().enumerate() { let(out,_)=learn.submit_game_action(&format!("w6-link-policy-answer-{index}"),None,&s.id,&item.id,&json!({"assignments":{"b1":bank_id(item,"Same",0),"b2":bank_id(item,"Same",0)}})).unwrap();assert_eq!(out.items[index].latest_outcome.as_deref(),Some("correct"));if index+1==s.items.len(){assert_eq!(out.status,"completed_full");} }
}

#[test]
fn wave6_review_undo_replays_a_pre_upgrade_tuple_receipt_without_mutation() {
 let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let ch=complete_chapter(&b,&t);let l=LearningService::new(b.clone());let(s,_)=l.start_or_resume_session("w6-old-undo-s",None,"chapter",Some(&t),Some(&ch),"flashcard","new",None,Some(1),None).unwrap();
 l.reveal_flashcard("w6-old-undo-r",None,&s.id,&s.items[0].id).unwrap();l.grade_flashcard("w6-old-undo-g",None,&s.id,&s.items[0].id,3).unwrap();let(undone,_)=l.undo_flashcard_grade("w6-old-undo",None,&s.id).unwrap();
 let old_shape=json!([undone,[],null]);b.db.lock_writer().unwrap().execute("UPDATE operation_log SET response_json=?1 WHERE request_id='w6-old-undo'",[old_shape.to_string()]).unwrap();let before=b.db.current_meta().unwrap();let(replayed,events)=l.undo_flashcard_grade_checked("w6-old-undo",None,&s.id,Some("obsolete-lease"),Some(1)).unwrap();assert_eq!(replayed.session_version,undone.session_version);assert!(events.is_empty());assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
}

#[test]
fn rv6_linked_mapping_without_bank_must_grade_the_projected_token() {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv6-map-topic",None,"Linked mapping","",None).unwrap();
 let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T04","text":"{{blank:b1}}","blanks":[{"id":"b1","accepted_answers":["Prompt"]}]})).unwrap();let(q,_)=lib.create_practice_entity("rv6-map-q",None,&t.id,None,"Question",&q).unwrap();
 let g:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":q.id,"mapping":{"b1":"tok-b1"}})).unwrap();let(g,_)=lib.create_practice_entity("rv6-map-g",None,&t.id,None,"Linked game",&g).unwrap();let(s,_)=l.start_or_resume_session("rv6-map-start",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();let item=s.items.iter().find(|i|i.entity_id==g.id).unwrap();println!("PROJECTED={}",item.public_payload);let(out,_)=l.submit_game_action("rv6-map-answer",None,&s.id,&item.id,&json!({"assignments":{"b1":bank_id(item,"Prompt",0)}})).unwrap();println!("ACTUAL_OUTCOME={:?} STATUS={}",out.items[0].latest_outcome,out.status);assert_eq!(out.items[0].latest_outcome.as_deref(),Some("correct"));
}


#[test]
fn rv6_linked_policy_rejects_an_impossible_override_atomically() {
    let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());
    let(t,_)=lib.create_topic("rv6-policy-t",None,"Policy","",None).unwrap();
    let p:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","sentence":"{{blank:b1}} {{blank:b2}}","blanks":["b1","b2"],"word_bank":[{"id":"t","text":"Same"}],"mapping":{"b1":"t","b2":"t"},"reuse_policy":"reusable"})).unwrap();
    let(source,_)=lib.create_practice_entity("rv6-policy-source",None,&t.id,None,"Source",&p).unwrap();
    let linked:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":source.id,"reuse_policy":"single_use"})).unwrap();
    let before=b.db.current_meta().unwrap();
    assert!(lib.create_practice_entity("rv6-policy-bad",None,&t.id,None,"Bad",&linked).is_err());
    assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
    assert_eq!(lib.get_topic_detail_with_mode(None,&t.id,true).unwrap().entities.len(),1);
}

#[test]
fn rv6_linked_owner_reusable_policy_is_used_by_the_grader() {
    let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv6-owner-t",None,"Owner","",None).unwrap();
    let p:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","sentence":"{{blank:b1}} {{blank:b2}}","blanks":["b1","b2"],"word_bank":[{"id":"t1","text":"Same"},{"id":"t2","text":"Same"}],"mapping":{"b1":"t1","b2":"t2"},"reuse_policy":"single_use"})).unwrap();
    let(source,_)=lib.create_practice_entity("rv6-owner-source",None,&t.id,None,"Source",&p).unwrap();
    let g:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":source.id,"reuse_policy":"reusable"})).unwrap();let(g,_)=lib.create_practice_entity("rv6-owner-g",None,&t.id,None,"Linked",&g).unwrap();
    let(s,_)=l.start_or_resume_session("rv6-owner-s",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();
    l.submit_game_action("rv6-owner-a1",None,&s.id,&s.items[0].id,&json!({"assignments":{"b1":bank_id(&s.items[0],"Same",0),"b2":bank_id(&s.items[0],"Same",1)}})).unwrap();
    let item=s.items.iter().find(|i|i.entity_id==g.id).unwrap();assert_eq!(item.public_payload["reuse_policy"],"reusable");
    let(out,_)=l.submit_game_action("rv6-owner-a2",None,&s.id,&item.id,&json!({"assignments":{"b1":bank_id(item,"Same",0),"b2":bank_id(item,"Same",0)}})).unwrap();
    assert_eq!(out.items.iter().find(|i|i.id==item.id).unwrap().latest_outcome.as_deref(),Some("correct"));
}

fn rv6_completion_fixture(count:usize)->(tempfile::TempDir,Arc<AppBootstrap>,LearningService,String,Vec<String>) {
    let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv6-legacy-t",None,"Legacy","",None).unwrap();
    let mut ids=Vec::new();
    for index in 0..count {
        let p:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","sentence":"{{blank:b1}} {{blank:b2}}","blanks":["b1","b2"],"word_bank":[{"id":"t","text":"Same"}],"mapping":{"b1":"t","b2":"t"},"reuse_policy":"reusable"})).unwrap();
        ids.push(lib.create_practice_entity(&format!("rv6-legacy-{index}"),None,&t.id,None,"Game",&p).unwrap().0.id);
    }
    (d,b,l,t.id,ids)
}
fn rv6_make_legacy_invalid(b:&Arc<AppBootstrap>,entity:&str) {
    // Fixture representing a policy contradiction accepted by the pre-fix application.
    let revision=uuid::Uuid::new_v4().to_string();let conn=b.db.lock_writer().unwrap();
    conn.execute("INSERT INTO content_revisions(id,entity_id,base_revision_id,origin,revision_class,title,payload_json,payload_hash,semantic_hash,source_ref_ids_json,created_at) SELECT ?1,entity_id,id,origin,'semantic',title,json_set(payload_json,'$.reuse_policy','single_use'),payload_hash,semantic_hash,source_ref_ids_json,created_at+1 FROM content_revisions WHERE id=(SELECT current_revision_id FROM entities WHERE id=?2)",rusqlite::params![revision,entity]).unwrap();
    conn.execute("UPDATE entities SET current_revision_id=?1,recall_revision_id=?1 WHERE id=?2",rusqlite::params![revision,entity]).unwrap();
    conn.execute("UPDATE session_items SET revision_id=?1 WHERE entity_id=?2",rusqlite::params![revision,entity]).unwrap();
}
#[test]
fn rv6_legacy_invalid_game_does_not_block_a_mixed_queue() {
    let(_d,b,l,t,ids)=rv6_completion_fixture(3);
    let(s,_)=l.start_or_resume_session("rv6-mixed-s",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,None).unwrap();
    rv6_make_legacy_invalid(&b,&ids[1]);
    let(resumed,_)=l.start_or_resume_session("rv6-mixed-r",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,Some(&s.id)).unwrap();
    assert_eq!(resumed.items.iter().find(|i|i.entity_id==ids[1]).unwrap().phase,"invalidated");
    for (n,id) in [ids[0].clone(),ids[2].clone()].iter().enumerate(){let it=s.items.iter().find(|i|&i.entity_id==id).unwrap();let(out,_)=l.submit_game_action(&format!("rv6-mixed-answer-{n}"),None,&s.id,&it.id,&json!({"assignments":{"b1":bank_id(it,"Same",0),"b2":bank_id(it,"Same",0)}})).unwrap();assert_eq!(out.items.iter().find(|i|i.id==it.id).unwrap().latest_outcome.as_deref(),Some("correct"));}
    let phase:String=b.db.lock_writer().unwrap().query_row("SELECT phase FROM session_items WHERE session_id=?1 AND entity_id=?2",rusqlite::params![s.id,ids[1]],|r|r.get(0)).unwrap();assert_eq!(phase,"front");
    let detail=LibraryService::new(b.clone()).get_topic_detail(None,&t).unwrap();assert_eq!(detail.entities.iter().find(|e|e.id==ids[1]).unwrap().practice_eligible,Some(false));
}
#[test]
fn rv6_only_invalid_legacy_queue_can_be_finished_without_a_new_queue() {
    let(_d,b,l,t,ids)=rv6_completion_fixture(1);let(s,_)=l.start_or_resume_session("rv6-only-s",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,None).unwrap();rv6_make_legacy_invalid(&b,&ids[0]);
    let err=l.start_or_resume_session("rv6-only-r",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,Some(&s.id)).unwrap_err();assert_eq!(err.code,"NO_ELIGIBLE_CONTENT");
    let snapshot=err.details.unwrap().remove("blocked_session").unwrap();assert_eq!(snapshot["id"],s.id);assert_eq!(snapshot["items"][0]["phase"],"invalidated");
    let(done,_)=l.finish_or_pause_session_checked("rv6-only-f",None,&s.id,true,0,s.lease_id.as_deref(),Some(s.session_version)).unwrap();assert_eq!(done.status,"completed_partial");assert_eq!(done.result_summary.unwrap().independent_wrong,0);
    let count:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM learning_sessions",[],|r|r.get(0)).unwrap();assert_eq!(count,1);
}
#[test]
fn rv6_new_queue_excludes_only_the_invalid_game() {
    let(_d,b,l,t,ids)=rv6_completion_fixture(2);rv6_make_legacy_invalid(&b,&ids[0]);let(s,_)=l.start_or_resume_session("rv6-new-s",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,None).unwrap();assert_eq!(s.items.len(),1);assert_eq!(s.items[0].entity_id,ids[1]);
}
#[test]
fn rv6_invalid_package_policy_is_rejected_before_publish() {
    let(d,b,_l,t,ids)=rv6_completion_fixture(1);let file=d.path().join("legacy.json");LibraryService::new(b.clone()).export_knowledge_json(None,&[t],&file).unwrap();let mut raw:serde_json::Value=serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let topic=&mut raw["topics"][0];let source=topic["entities"][0].clone();let mut owner=source.clone();owner["id"]=json!("rv6-import-owner");owner["payload"]=json!({"template_id":"G-T04","cloze_ref":ids[0],"reuse_policy":"single_use"});topic["entities"].as_array_mut().unwrap().push(owner);fs::write(&file,raw.to_string()).unwrap();
    let before=b.db.current_meta().unwrap();let svc=ImportService::new(b.clone());let h=svc.register_native_paths(&[file]);let(batch,_)=svc.start_import("rv6-json-b",None,&StartImportPayload{handle_ids:vec![h[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();let job=svc.process_job(&batch.job_ids[0]).unwrap().0;assert_eq!(job.state,"failed");assert_eq!(job.error_code.as_deref(),Some("INVALID_PACKAGE"));let count:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM topics",[],|r|r.get(0)).unwrap();assert_eq!(count,1);assert!(b.db.current_meta().unwrap().data_revision>=before.data_revision);
}


use knowledge_desktop_lib::app_services::learning_service::{ReportTimeContext,SessionSnapshot};
fn rv6_report_fixture(count:usize)->(tempfile::TempDir,Arc<AppBootstrap>,LearningService,SessionSnapshot) {
    let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv6-time-t",None,"Time","",None).unwrap();
    for i in 0..count {let p:TemplatePayload=serde_json::from_value(json!({"template_id":"F-T02","term":format!("Term{i}"),"definition":format!("Definition{i}")})).unwrap();lib.create_practice_entity(&format!("rv6-time-card-{i}"),None,&t.id,None,"Card",&p).unwrap();}
    let(s,_)=l.start_or_resume_session("rv6-time-start",None,"topic",Some(&t.id),None,"flashcard","practice",None,None,None).unwrap();(d,b,l,s)
}
fn rv6_time(s:&SessionSnapshot,base:i64,segment:i64)->ReportTimeContext {
    ReportTimeContext { active_segment_ms:segment,duration_base_ms:base,lease_id:s.lease_id.clone().unwrap(),expected_session_version:s.session_version }
}
fn rv6_duration(b:&AppBootstrap,sid:&str)->i64 {b.db.lock_writer().unwrap().query_row("SELECT active_duration_ms FROM learning_sessions WHERE id=?1",[sid],|r|r.get(0)).unwrap()}
#[test]
fn rv6_report_time_is_durable_before_refresh_and_receipt_replay() {
    for count in [1,2] {
        let(_d,b,l,s)=rv6_report_fixture(count);let time=rv6_time(&s,0,5000);let it=&s.items[0];
        let(id,events)=l.report_content_issue_with_time("rv6-time-report",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),true,Some(&time)).unwrap();assert!(!events.is_empty());assert_eq!(rv6_duration(&b,&s.id),5000);
        let before=b.db.current_meta().unwrap();let(replayed,events)=l.report_content_issue_with_time("rv6-time-report",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),true,Some(&time)).unwrap();assert_eq!(id,replayed);assert!(events.is_empty());assert_eq!(rv6_duration(&b,&s.id),5000);assert_eq!(before.data_revision,b.db.current_meta().unwrap().data_revision);
        if count==1 {let status:String=b.db.lock_writer().unwrap().query_row("SELECT status FROM learning_sessions WHERE id=?1",[&s.id],|r|r.get(0)).unwrap();assert_eq!(status,"completed_partial");}
    }
}
#[test]
fn rv6_report_subtracts_duration_already_billed_by_reveal() {
    let(_d,b,l,s)=rv6_report_fixture(2);b.db.lock_writer().unwrap().execute("UPDATE learning_sessions SET active_duration_ms=2000 WHERE id=?1",[&s.id]).unwrap();let time=rv6_time(&s,0,5000);let it=&s.items[0];
    l.report_content_issue_with_time("rv6-time-overlap",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),false,Some(&time)).unwrap();assert_eq!(rv6_duration(&b,&s.id),5000);
}
#[test]
fn rv6_report_rejects_a_foreign_lease_version_item_or_time_base_without_writes() {
    for case in 0..4 {
        let(_d,b,l,s)=rv6_report_fixture(2);let mut time=rv6_time(&s,0,5000);if case==0 {time.lease_id="foreign".into();}if case==1 {time.expected_session_version+=1;}if case==3 {time.duration_base_ms=1;}
        let it=&s.items[0];let item=if case==2 {&s.items[1].id}else{&it.id};let before=b.db.current_meta().unwrap();let error=l.report_content_issue_with_time("rv6-time-denied",None,&it.entity_id,"user_reported","",Some(&s.id),Some(item),false,Some(&time)).unwrap_err();assert!(matches!(error.code.as_str(),"SESSION_LEASE_CONFLICT"|"SESSION_VERSION_CONFLICT"|"INVALID_INPUT"));assert_eq!(rv6_duration(&b,&s.id),0);assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
        let n:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM review_issues",[],|r|r.get(0)).unwrap();assert_eq!(n,0);
    }
}
#[test]
fn rv6_report_time_issue_and_receipt_roll_back_together() {
    let(_d,b,l,s)=rv6_report_fixture(2);let time=rv6_time(&s,0,5000);let it=&s.items[0];b.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER rv6_fail_report BEFORE UPDATE ON db_meta BEGIN SELECT RAISE(ABORT,'rv6-report-rollback');END;").unwrap();
    assert!(l.report_content_issue_with_time("rv6-time-rollback",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),true,Some(&time)).is_err());assert_eq!(rv6_duration(&b,&s.id),0);
    let n:i64=b.db.lock_writer().unwrap().query_row("SELECT (SELECT COUNT(*) FROM review_issues)+(SELECT COUNT(*) FROM operation_log WHERE request_id='rv6-time-rollback')",[],|r|r.get(0)).unwrap();assert_eq!(n,0);
    b.db.lock_writer().unwrap().execute_batch("DROP TRIGGER rv6_fail_report;").unwrap();l.report_content_issue_with_time("rv6-time-rollback",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),true,Some(&time)).unwrap();assert_eq!(rv6_duration(&b,&s.id),5000);
}
#[test]
fn rv6_report_legacy_receipt_keeps_the_original_payload_fingerprint() {
    let(_d,b,l,s)=rv6_report_fixture(2);let it=&s.items[0];let(id,_)=l.report_content_issue("rv6-time-legacy",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),false).unwrap();let before=b.db.current_meta().unwrap();
    let(replayed,events)=l.report_content_issue_with_time("rv6-time-legacy",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),false,None).unwrap();assert_eq!(id,replayed);assert!(events.is_empty());assert_eq!(before.data_revision,b.db.current_meta().unwrap().data_revision);assert_eq!(rv6_duration(&b,&s.id),0);
}

#[test]
fn rv6_completed_game_history_survives_a_now_invalid_reference() {
    let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv6-history-t",None,"History","",None).unwrap();
    let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T04","text":"{{blank:b1}}","blanks":[{"id":"b1","accepted_answers":["Prompt"]}]})).unwrap();let(q,_)=lib.create_practice_entity("rv6-history-q",None,&t.id,None,"Q",&q).unwrap();let g:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":q.id,"mapping":{"b1":"tok-b1"}})).unwrap();lib.create_practice_entity("rv6-history-g",None,&t.id,None,"G",&g).unwrap();let(s,_)=l.start_or_resume_session("rv6-history-s",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();let(done,_)=l.submit_game_action("rv6-history-a",None,&s.id,&s.items[0].id,&json!({"assignments":{"b1":bank_id(&s.items[0],"Prompt",0)}})).unwrap();assert_eq!(done.status,"completed_full");
    let updated:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T04","text":"{{blank:b2}}","blanks":[{"id":"b2","accepted_answers":["Other"]}]})).unwrap();lib.publish_content_revision("rv6-history-p",None,&q.id,"Q",&updated).unwrap();let before=b.db.current_meta().unwrap();let(history,_)=l.start_or_resume_session("rv6-history-open",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,Some(&s.id)).unwrap();assert_eq!(history.items[0].phase,"resolved");assert_eq!(history.items[0].latest_outcome.as_deref(),Some("correct"));assert_eq!(history.result_summary.unwrap().independent_correct,1);assert!(b.db.current_meta().unwrap().data_revision>=before.data_revision);
}

#[test]
fn rv6_report_preserves_the_existing_nonreading_idle_cap() {
 let(_d,b,l,s)=rv6_report_fixture(2);let time=rv6_time(&s,0,600000);let it=&s.items[0];l.report_content_issue_with_time("rv6-idle-report",None,&it.entity_id,"user_reported","",Some(&s.id),Some(&it.id),false,Some(&time)).unwrap();assert_eq!(rv6_duration(&b,&s.id),300000);
}

#[test]
fn rv6_review_paused_invalid_queue_cannot_rollback_a_valid_publish() {
    let(_d,b,l,t,ids)=rv6_completion_fixture(2);
    let(s,_)=l.start_or_resume_session("probe-paused-s",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,None).unwrap();
    let(p,_)=l.finish_or_pause_session_checked("probe-paused",None,&s.id,false,0,s.lease_id.as_deref(),Some(s.session_version)).unwrap();
    assert_eq!(p.status,"paused");rv6_make_legacy_invalid(&b,&ids[0]);
    let lib=LibraryService::new(b.clone());let before=b.db.current_meta().unwrap();let valid=lib.get_topic_detail_with_mode(None,&t,true).unwrap().entities.into_iter().find(|e|e.id==ids[1]).unwrap();
    let mut changed=valid.payload.clone();changed["word_bank"][0]["text"]=json!("Other");
    lib.publish_content_revision("probe-update",None,&ids[1],"Changed valid game",&serde_json::from_value(changed).unwrap()).unwrap();
    let after=lib.get_topic_detail_with_mode(None,&t,true).unwrap().entities.into_iter().find(|e|e.id==ids[1]).unwrap();
    assert_ne!(valid.current_revision_id,after.current_revision_id);assert!(b.db.current_meta().unwrap().data_revision>before.data_revision);
    let error=l.start_or_resume_session("rv6-paused-reopen",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,Some(&s.id)).unwrap_err();assert_eq!(error.code,"NO_ELIGIBLE_CONTENT");
    let snapshot=error.details.unwrap().remove("blocked_session").unwrap();assert_eq!(snapshot["status"],"paused");
    let(done,_)=l.finish_or_pause_session_checked("rv6-paused-done",None,&s.id,true,0,None,snapshot["session_version"].as_i64()).unwrap();assert_eq!(done.status,"completed_partial");
}

#[test]
fn rv6_review_semantic_changes_invalidate_all_transitive_pending_games() {
    let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv6-transitive-t",None,"Chain","",None).unwrap();
    let mut raw=json!({"template_id":"G-T04","sentence":"{{blank:b1}}","blanks":["b1"],"word_bank":[{"id":"t","text":"Original answer"}],"mapping":{"b1":"t"}});
    let(source,_)=lib.create_practice_entity("rv6-transitive-base",None,&t.id,None,"Base",&serde_json::from_value(raw.clone()).unwrap()).unwrap();let mut e=source.clone();for label in ["Mid","Top"]{e=lib.create_practice_entity(label,None,&t.id,None,label,&serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":e.id})).unwrap()).unwrap().0;}
    let(s,_)=l.start_or_resume_session("rv6-transitive-s",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();let top=s.items.iter().find(|i|i.entity_id==e.id).unwrap();raw["word_bank"][0]["text"]=json!("Different answer");lib.publish_content_revision("rv6-transitive-p",None,&source.id,"Base",&serde_json::from_value(raw).unwrap()).unwrap();
    let phases:Vec<String>={let c=b.db.lock_writer().unwrap();let mut q=c.prepare("SELECT phase FROM session_items WHERE session_id=?1").unwrap();q.query_map([&s.id],|r|r.get(0)).unwrap().collect::<Result<_,_>>().unwrap()};assert!(phases.iter().all(|p|p=="invalidated"),"old phases: {phases:?}");
    assert!(l.submit_game_action_checked("rv6-transitive-old",None,&s.id,&top.id,&json!({"assignments":{"b1":"t"}}),s.lease_id.as_deref(),Some(s.session_version)).is_err());
    let(fresh,_)=l.start_or_resume_session("rv6-transitive-new",None,"topic",Some(&t.id),None,"game","practice",Some("G-T04"),None,None).unwrap();let item=fresh.items.iter().find(|i|i.entity_id==e.id).unwrap();assert_eq!(item.public_payload["word_bank"][0]["text"],"Different answer");
}


// RV7: exact report recovery must never compile a replacement queue.
fn rv7_resume(l:&LearningService,s:&SessionSnapshot,request:&str)->Result<SessionSnapshot,knowledge_desktop_lib::domain::types::DomainError> {
 l.start_or_resume_session_with_policy(request,None,&s.scope_kind,s.topic_id.as_deref(),s.chapter_id.as_deref(),&s.mode,&s.submode,s.game_type.as_deref(),None,Some(&s.id),true).map(|(snapshot,_)|snapshot)
}
#[test]
fn rv7_strict_recovery_keeps_the_invalidated_session_without_a_replacement() {
 let(_d,b,l,s)=rv6_report_fixture(1);let item=&s.items[0];
 l.finish_or_pause_session_checked("rv7-pause",None,&s.id,false,0,s.lease_id.as_deref(),Some(s.session_version)).unwrap();
 let changed:TemplatePayload=serde_json::from_value(json!({"template_id":"F-T02","term":"Changed","definition":"Changed answer"})).unwrap();
 LibraryService::new(b.clone()).publish_content_revision("rv7-edit",None,&item.entity_id,"Changed",&changed).unwrap();
 let before=b.db.current_meta().unwrap();let fresh=rv7_resume(&l,&s,"rv7-strict-old").unwrap();
 assert_eq!(fresh.id,s.id);assert_eq!(fresh.status,"invalidated");assert!(fresh.lease_id.is_none());assert_eq!(fresh.active_duration_ms,0);
 let conn=b.db.lock_writer().unwrap();let n:i64=conn.query_row("SELECT COUNT(*) FROM learning_sessions",[],|r|r.get(0)).unwrap();assert_eq!(n,1);drop(conn);assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
}
#[test]
fn rv7_strict_terminal_and_missing_recovery_has_no_foreground_side_effects() {
 for status in ["completed_full","completed_partial","invalidated","archived","missing"] {
  let(_d,b,l,mut s)=rv6_report_fixture(1);
  if status=="missing"{s.id="missing-session".into();}else{b.db.lock_writer().unwrap().execute("UPDATE learning_sessions SET status=?1,lease_id=NULL WHERE id=?2",rusqlite::params![status,&s.id]).unwrap();}
  let before=b.db.current_meta().unwrap();let result=rv7_resume(&l,&s,"rv7-terminal");
  if status=="missing"{assert_eq!(result.unwrap_err().code,"SESSION_NOT_FOUND");}else{let fresh=result.unwrap();assert_eq!(fresh.id,s.id);assert_eq!(fresh.status,status);assert!(fresh.lease_id.is_none());}
  let n:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM learning_sessions",[],|r|r.get(0)).unwrap();assert_eq!(n,1);assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
 }
}
#[test]
fn rv7_strict_resume_validates_identity_and_requires_an_id() {
 for field in ["scope","topic","mode","submode","game","missing-id"] {
  let(_d,b,l,s)=rv6_report_fixture(1);let before=b.db.current_meta().unwrap();
  let result=l.start_or_resume_session_with_policy("rv7-bad-context",None,if field=="scope"{"standalone"}else{&s.scope_kind},if field=="topic"{Some("foreign-topic")}else{s.topic_id.as_deref()},s.chapter_id.as_deref(),if field=="mode"{"qa"}else{&s.mode},if field=="submode"{"extra"}else{&s.submode},if field=="game"{Some("G-T04")}else{s.game_type.as_deref()},None,if field=="missing-id"{None}else{Some(&s.id)},true);
  assert_eq!(result.unwrap_err().code,"INVALID_INPUT","field {field}");assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
 }
}
#[test]
fn rv7_strict_resume_receipt_is_stable_and_default_receipt_is_compatible() {
 let(_d,b,l,s)=rv6_report_fixture(1);let fresh=rv7_resume(&l,&s,"rv7-replay").unwrap();assert_eq!(fresh.id,s.id);assert_eq!(fresh.session_version,s.session_version+1);assert_ne!(fresh.lease_id,s.lease_id);
 let before=b.db.current_meta().unwrap();let replay=rv7_resume(&l,&s,"rv7-replay").unwrap();assert_eq!(replay.lease_id,fresh.lease_id);assert_eq!(replay.session_version,fresh.session_version);assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
 let(old,_)=l.start_or_resume_session("rv7-legacy-resume",None,&s.scope_kind,s.topic_id.as_deref(),s.chapter_id.as_deref(),&s.mode,&s.submode,s.game_type.as_deref(),None,Some(&s.id)).unwrap();let before=b.db.current_meta().unwrap();
 let(compatible,events)=l.start_or_resume_session_with_policy("rv7-legacy-resume",None,&s.scope_kind,s.topic_id.as_deref(),s.chapter_id.as_deref(),&s.mode,&s.submode,s.game_type.as_deref(),None,Some(&s.id),false).unwrap();assert_eq!(old.lease_id,compatible.lease_id);assert!(events.is_empty());assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
}
#[test]
fn rv7_strict_invalid_game_recovery_preserves_the_blocked_queue() {
 let(_d,b,l,t,ids)=rv6_completion_fixture(1);let(s,_)=l.start_or_resume_session("rv7-blocked-start",None,"topic",Some(&t),None,"game","practice",Some("G-T04"),None,None).unwrap();rv6_make_legacy_invalid(&b,&ids[0]);let before=b.db.current_meta().unwrap();let error=rv7_resume(&l,&s,"rv7-blocked-recover").unwrap_err();assert_eq!(error.code,"NO_ELIGIBLE_CONTENT");assert_eq!(error.details.unwrap()["blocked_session"]["id"],s.id);assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
}


fn rv7_export_chain(status:&str,game_source:bool)->(tempfile::TempDir,Arc<AppBootstrap>,String,std::path::PathBuf) {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv7-package-topic",None,"Linked package","",None).unwrap();
 let raw=if game_source {json!({"template_id":"G-T04","sentence":"{{blank:b1}}","blanks":["b1"],"word_bank":[{"id":"t","text":"Answer"}],"mapping":{"b1":"t"}})}else{json!({"template_id":"Q-T04","text":"{{blank:b1}}","blanks":[{"id":"b1","accepted_answers":["Answer"]}]})};
 let(source,_)=lib.create_practice_entity("rv7-package-source",None,&t.id,None,"Source",&serde_json::from_value(raw).unwrap()).unwrap();let mut id=source.id.clone();
 for label in ["Mid","Top"] {id=lib.create_practice_entity(label,None,&t.id,None,label,&serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":id})).unwrap()).unwrap().0.id;}
 if status=="suspended" {l.report_content_issue("rv7-package-report",None,&source.id,"bad-answer","Inspect source",None,None,false).unwrap();}
 if status=="quarantined" {b.db.lock_writer().unwrap().execute("UPDATE entities SET status='quarantined' WHERE id=?1",[&source.id]).unwrap();}
 let file=d.path().join("linked.json");lib.export_knowledge_json(None,&[t.id.clone()],&file).unwrap();(d,b,t.id,file)
}
fn rv7_run_import(b:&Arc<AppBootstrap>,file:std::path::PathBuf,request:&str)->knowledge_desktop_lib::app_services::import_service::TaskJobView {
 let svc=ImportService::new(b.clone());let h=svc.register_native_paths(&[file]);let(batch,_)=svc.start_import(request,None,&StartImportPayload{handle_ids:vec![h[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();svc.process_job(&batch.job_ids[0]).unwrap().0
}
fn rv7_graph_signature(raw:&serde_json::Value)->serde_json::Value {
 let nodes=raw["topics"][0]["entities"].as_array().unwrap();let names:std::collections::HashMap<&str,&str>=nodes.iter().map(|n|(n["id"].as_str().unwrap(),n["title"].as_str().unwrap())).collect();
 let mut normalized=std::collections::BTreeMap::new();for node in nodes {let mut payload=node["payload"].clone();if let Some(id)=payload.get("cloze_ref").and_then(|v|v.as_str()).map(str::to_owned){payload["cloze_ref"]=json!(names[id.as_str()]);}let mut deps:Vec<&str>=node["dependency_ids"].as_array().unwrap().iter().map(|id|names[id.as_str().unwrap()]).collect();deps.sort();normalized.insert(node["title"].as_str().unwrap(),json!({"kind":node["kind"],"status":node["status"],"payload":payload,"dependencies":deps}));}json!(normalized)
}
#[test]
fn rv7_package_roundtrip_preserves_status_links_and_transitive_gate() {
 for game_source in [false,true] {for status in ["valid","suspended","quarantined"] {
  let(d,b,_original,file)=rv7_export_chain(status,game_source);let mut raw:serde_json::Value=serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();raw["topics"][0]["entities"].as_array_mut().unwrap().reverse();fs::write(&file,raw.to_string()).unwrap();
  let job=rv7_run_import(&b,file,"rv7-package-import");assert_eq!(job.state,"completed","status={status} game={game_source} error={:?}",job.error_code);assert_eq!(job.published_topic_ids.len(),1);let tid=&job.published_topic_ids[0];let lib=LibraryService::new(b.clone());let detail=lib.get_topic_detail_with_mode(None,tid,true).unwrap();assert_eq!(detail.entities.len(),3);
  let invalid_links:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM content_dependencies cd JOIN content_revisions owner ON owner.id=cd.owner_revision_id JOIN entities oe ON oe.id=owner.entity_id JOIN entities target ON target.id=cd.target_entity_id WHERE oe.topic_id=?1 AND (target.topic_id!=oe.topic_id OR target.current_revision_id!=cd.target_revision_id)",[tid],|r|r.get(0)).unwrap();assert_eq!(invalid_links,0);
  let source=detail.entities.iter().find(|e|e.title=="Source").unwrap();assert_eq!(source.status,status);
  let output=d.path().join("roundtrip.json");lib.export_knowledge_json(None,&[tid.clone()],&output).unwrap();let after:serde_json::Value=serde_json::from_slice(&fs::read(output).unwrap()).unwrap();assert_eq!(rv7_graph_signature(&after),rv7_graph_signature(&raw));assert_ne!(after["topics"][0]["id"],raw["topics"][0]["id"]);
  let l=LearningService::new(b.clone());let result=l.start_or_resume_session("rv7-package-play",None,"topic",Some(tid),None,"game","practice",Some("G-T04"),None,None);
  if status=="valid" {let(s,_)=result.unwrap();let mut last=s.clone();for (n,item) in s.items.iter().enumerate(){last=l.submit_game_action(&format!("rv7-package-answer-{n}"),None,&s.id,&item.id,&json!({"assignments":{"b1":bank_id(item,"Answer",0)}})).unwrap().0;}assert_eq!(last.status,"completed_full");}
  else {assert_eq!(result.unwrap_err().code,"NO_ELIGIBLE_CONTENT");for entity in detail.entities.iter().filter(|e|e.kind=="game_content"){assert_eq!(entity.practice_eligible,Some(false),"{}",entity.title);}}
 }}
}
#[test]
fn rv7_package_restore_still_rejects_broken_graphs_and_impossible_payloads() {
 for defect in ["missing","cross-topic","wrong-type","cycle","impossible-policy","invalid-status"] {
  let(_d,b,_tid,file)=rv7_export_chain("valid",true);let mut raw:serde_json::Value=serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();let nodes=raw["topics"][0]["entities"].as_array_mut().unwrap();let source=nodes.iter().position(|n|n["title"]=="Source").unwrap();let top=nodes.iter().position(|n|n["title"]=="Top").unwrap();
  if defect=="missing"{nodes[top]["payload"]["cloze_ref"]=json!("missing");}
  if defect=="wrong-type" {nodes[source]["kind"]=json!("flashcard");nodes[source]["payload"]=json!({"template_id":"F-T02","term":"T","definition":"D"});}
  if defect=="cycle" {nodes[source]["payload"]=json!({"template_id":"G-T04","cloze_ref":nodes[top]["id"]});}
  if defect=="impossible-policy" {nodes[source]["payload"]=json!({"template_id":"G-T04","sentence":"{{blank:b1}} {{blank:b2}}","blanks":["b1","b2"],"word_bank":[{"id":"t","text":"Answer"}],"mapping":{"b1":"t","b2":"t"},"reuse_policy":"reusable"});nodes[top]["payload"]["reuse_policy"]=json!("single_use");}
  if defect=="invalid-status"{nodes[source]["status"]=json!("invalid");}
  if defect=="cross-topic" {
   nodes[top]["payload"]["cloze_ref"]=json!("other-source");
   let mut other=raw["topics"][0].clone();other["id"]=json!("other-topic");other["title"]=json!("Other topic");other["entities"]=json!([{"id":"other-source","parent_id":null,"kind":"game_content","sort_order":1,"title":"Other source","status":"valid","payload":{"template_id":"G-T04","sentence":"{{blank:b1}}","blanks":["b1"],"word_bank":[{"id":"t","text":"A"}],"mapping":{"b1":"t"}},"dependency_ids":[],"source_version_ids":[],"source_ref_ids":[]}]);raw["topics"].as_array_mut().unwrap().push(other);
  }
  fs::write(&file,raw.to_string()).unwrap();let job=rv7_run_import(&b,file,"rv7-bad-package");assert_eq!(job.state,"failed","{defect}");let n:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM topics",[],|r|r.get(0)).unwrap();assert_eq!(n,1);
 }
}
#[test]
fn rv7_library_create_publish_and_review_keep_playable_reference_policy() {
 let(_d,b,tid,_file)=rv7_export_chain("suspended",false);let lib=LibraryService::new(b.clone());let detail=lib.get_topic_detail_with_mode(None,&tid,true).unwrap();let source=detail.entities.iter().find(|e|e.title=="Source").unwrap();let owner=detail.entities.iter().find(|e|e.title=="Mid").unwrap();let payload:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T04","cloze_ref":source.id})).unwrap();
 let before=b.db.current_meta().unwrap();assert_eq!(lib.create_practice_entity("rv7-default-create",None,&tid,None,"New",&payload).unwrap_err().code,"CONTENT_INVALID");assert_eq!(lib.publish_content_revision("rv7-default-publish",None,&owner.id,"Updated",&payload).unwrap_err().code,"CONTENT_INVALID");assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
 let conn=b.db.lock_writer().unwrap();conn.execute("INSERT INTO review_issues(id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,state,proposed_payload_json,created_at,updated_at) VALUES ('rv7-proposal',?1,?2,?3,'proposal','source_changed','Proposal','','open',?4,1,1)",rusqlite::params![&tid,&owner.id,&owner.current_revision_id,serde_json::to_string(&payload).unwrap()]).unwrap();drop(conn);
 assert_eq!(lib.resolve_or_dismiss_issue("rv7-default-apply",None,"rv7-proposal","apply").unwrap_err().code,"CONTENT_INVALID");let state:String=b.db.lock_writer().unwrap().query_row("SELECT state FROM review_issues WHERE id='rv7-proposal'",[],|r|r.get(0)).unwrap();assert_eq!(state,"open");
}
#[test]
fn rv7_package_publish_failure_rolls_back_graph_fts_receipt_and_success_events() {
 let(_d,b,tid,file)=rv7_export_chain("valid",false);let lib=LibraryService::new(b.clone());let(second,_)=lib.create_topic("rv7-atomic-second",None,"Second","",None).unwrap();let p:TemplatePayload=serde_json::from_value(json!({"template_id":"F-T02","term":"T","definition":"D"})).unwrap();lib.create_practice_entity("rv7-atomic-card",None,&second.id,None,"Card",&p).unwrap();lib.export_knowledge_json(None,&[tid,second.id],&file).unwrap();
 let counts=|b:&Arc<AppBootstrap>|{let c=b.db.lock_writer().unwrap();["topics","entities","content_revisions","content_dependencies","search_fts","document_versions","topic_documents"].iter().map(|table|c.query_row(&format!("SELECT COUNT(*) FROM {table}"),[],|r|r.get::<_,i64>(0)).unwrap()).collect::<Vec<_>>()};let before=counts(&b);
 let conn=b.db.lock_writer().unwrap();let success_before:i64=conn.query_row("SELECT COUNT(*) FROM event_outbox WHERE (event_type='knowledge.changed' AND json_extract(payload_json,'$.subtype')='import_json') OR (event_type='import.job_finished' AND json_extract(payload_json,'$.state')='completed')",[],|r|r.get(0)).unwrap();conn.execute_batch("CREATE TRIGGER rv7_fail_completed BEFORE UPDATE ON import_jobs WHEN NEW.state='completed' BEGIN SELECT RAISE(ABORT,'rv7-finalize-failure');END;").unwrap();drop(conn);
 let job=rv7_run_import(&b,file,"rv7-atomic-import");assert_eq!(job.state,"failed");assert!(job.published_topic_ids.is_empty());assert_eq!(counts(&b),before);
 let conn=b.db.lock_writer().unwrap();let success_after:i64=conn.query_row("SELECT COUNT(*) FROM event_outbox WHERE (event_type='knowledge.changed' AND json_extract(payload_json,'$.subtype')='import_json') OR (event_type='import.job_finished' AND json_extract(payload_json,'$.state')='completed')",[],|r|r.get(0)).unwrap();assert_eq!(success_after,success_before);let receipts:i64=conn.query_row("SELECT COUNT(*) FROM operation_log WHERE command='import_json_package'",[],|r|r.get(0)).unwrap();assert_eq!(receipts,0);
}


#[test]
fn rv7_review_recovery_never_takes_another_foreground_lease() {
 let(_d,b,l,old)=rv6_report_fixture(2);let(new,_)=l.start_or_resume_session("rv7-review-new",None,"global",None,None,"flashcard","practice",None,None,None).unwrap();assert_ne!(old.id,new.id);
 let item=&old.items[0];let time=rv6_time(&old,0,2500);let denied=l.report_content_issue_with_time("rv7-review-stale",None,&item.entity_id,"display","Old",Some(&old.id),Some(&item.id),false,Some(&time)).unwrap_err();assert_eq!(denied.code,"SESSION_LEASE_CONFLICT");let before=b.db.current_meta().unwrap();
 let result=rv7_resume(&l,&old,"rv7-review-auto-recovery");let error=result.unwrap_err();assert_eq!(error.code,"SESSION_LEASE_CONFLICT");assert_eq!(error.details.unwrap()["blocked_session"]["id"],old.id);
 let foreground:(String,Option<String>,i64,i64)=b.db.lock_writer().unwrap().query_row("SELECT status,lease_id,session_version,active_duration_ms FROM learning_sessions WHERE id=?1",[&new.id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();assert_eq!(foreground,("active".into(),new.lease_id,new.session_version,new.active_duration_ms));assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
 // An explicit ordinary user switch must retain the existing ownership-transfer behavior.
 let(switched,_)=l.start_or_resume_session("rv7-review-explicit-switch",None,&old.scope_kind,old.topic_id.as_deref(),old.chapter_id.as_deref(),&old.mode,&old.submode,old.game_type.as_deref(),None,Some(&old.id)).unwrap();assert_eq!(switched.id,old.id);assert_eq!(switched.status,"active");let status:String=b.db.lock_writer().unwrap().query_row("SELECT status FROM learning_sessions WHERE id=?1",[&new.id],|r|r.get(0)).unwrap();assert_eq!(status,"paused");
}
fn rv7_historical_qa_fixture()->(tempfile::TempDir,Arc<AppBootstrap>,LearningService,SessionSnapshot) {
 let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("rv7-review-qa-topic",None,"History","",None).unwrap();let payload:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T03","question":"Original question","reference_answer":"Reference","criteria":["Correct"]})).unwrap();
 for n in 0..2 {lib.create_practice_entity(&format!("rv7-review-qa-{n}"),None,&t.id,None,&format!("Question{n}"),&payload).unwrap();}
 let(s,_)=l.start_or_resume_session("rv7-review-qa-start",None,"topic",Some(&t.id),None,"qa","practice",None,None,None).unwrap();l.submit_qa_answer("rv7-review-qa-answer",None,&s.id,&s.items[0].id,&json!({"text":"Response"})).unwrap();let(s,_)=l.submit_self_assessment("rv7-review-qa-self",None,&s.id,&s.items[0].id,"self_correct").unwrap();assert_eq!(s.items[0].phase,"self_assessed");assert_ne!(s.cursor_index,0);(d,b,l,s)
}
#[test]
fn rv7_review_timed_report_pins_the_occurrence_revision_before_billing() {
 for change in ["semantic","cosmetic"] {
  let(_d,b,l,s)=rv7_historical_qa_fixture();let item=&s.items[0];let raw=if change=="semantic"{json!({"template_id":"Q-T03","question":"Corrected question","reference_answer":"Corrected answer","criteria":["Correct"]})}else{json!({"template_id":"Q-T03","question":"Original question","reference_answer":"Reference","criteria":["Correct"],"explanation":"Cosmetic explanation"})};
  let(updated,_)=LibraryService::new(b.clone()).publish_content_revision("rv7-review-source-edit",None,&item.entity_id,"Updated",&serde_json::from_value(raw).unwrap()).unwrap();let revision=updated.current_revision_id.unwrap();assert_ne!(revision,item.revision_id);
  rv7_resume(&l,&s,"rv7-review-other-resume").unwrap();let denied=l.report_content_issue_with_time("rv7-review-old-report",None,&item.entity_id,"bad-answer","Historical answer",Some(&s.id),Some(&item.id),false,Some(&rv6_time(&s,0,2000))).unwrap_err();assert_eq!(denied.code,"SESSION_LEASE_CONFLICT");let fresh=rv7_resume(&l,&s,"rv7-review-report-refresh").unwrap();let old_item=fresh.items.iter().find(|i|i.id==item.id).unwrap();assert_eq!(old_item.phase,"self_assessed");assert_eq!(old_item.revision_id,item.revision_id);let time=rv6_time(&fresh,fresh.active_duration_ms,2000);let before=b.db.current_meta().unwrap();let duration=rv6_duration(&b,&s.id);
  let error=l.report_content_issue_with_time("rv7-review-report-denied",None,&item.entity_id,"bad-answer","Historical answer",Some(&s.id),Some(&item.id),false,Some(&time)).unwrap_err();assert_eq!(error.code,"REVISION_CONFLICT");assert_eq!(rv6_duration(&b,&s.id),duration);assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
  let c=b.db.lock_writer().unwrap();let entity:(String,String)=c.query_row("SELECT status,current_revision_id FROM entities WHERE id=?1",[&item.entity_id],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();assert_eq!(entity,("valid".into(),revision));let issues:i64=c.query_row("SELECT COUNT(*) FROM review_issues",[],|r|r.get(0)).unwrap();assert_eq!(issues,0);let receipt:i64=c.query_row("SELECT COUNT(*) FROM operation_log WHERE request_id='rv7-review-report-denied'",[],|r|r.get(0)).unwrap();assert_eq!(receipt,0);let phase:String=c.query_row("SELECT phase FROM session_items WHERE id=?1",[&item.id],|r|r.get(0)).unwrap();assert_eq!(phase,"self_assessed");
 }
}
#[test]
fn rv7_review_same_revision_non_cursor_report_and_receipt_still_work() {
 let(_d,b,l,s)=rv7_historical_qa_fixture();let item=&s.items[0];let time=rv6_time(&s,s.active_duration_ms,2000);let(id,_)=l.report_content_issue_with_time("rv7-review-same-report",None,&item.entity_id,"bad-answer","Same revision",Some(&s.id),Some(&item.id),false,Some(&time)).unwrap();let before=b.db.current_meta().unwrap();let duration=rv6_duration(&b,&s.id);let(replay,events)=l.report_content_issue_with_time("rv7-review-same-report",None,&item.entity_id,"bad-answer","Same revision",Some(&s.id),Some(&item.id),false,Some(&time)).unwrap();assert_eq!(id,replay);assert!(events.is_empty());assert_eq!(rv6_duration(&b,&s.id),duration);assert_eq!(b.db.current_meta().unwrap().data_revision,before.data_revision);
 let c=b.db.lock_writer().unwrap();let(target,status):(String,String)=c.query_row("SELECT r.target_revision_id,e.status FROM review_issues r JOIN entities e ON e.id=r.target_entity_id WHERE r.id=?1",[&id],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();assert_eq!(target,item.revision_id);assert_eq!(status,"suspended");
}


#[test]
fn rv7_review_missing_declared_dependencies_are_rejected_before_remap() {
 for status in ["valid","suspended"] {for defect in ["missing","empty","other-topic"] {
  let(_d,b,tid,file)=rv7_export_chain(status,false);let lib=LibraryService::new(b.clone());let(other,_)=lib.create_topic("rv7-review-other-topic",None,"Other","",None).unwrap();let p:TemplatePayload=serde_json::from_value(json!({"template_id":"F-T02","term":"Other","definition":"Other answer"})).unwrap();let(other_item,_)=lib.create_practice_entity("rv7-review-other-item",None,&other.id,None,"Other item",&p).unwrap();lib.export_knowledge_json(None,&[tid,other.id],&file).unwrap();
  let mut raw:serde_json::Value=serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();let top=raw["topics"][0]["entities"].as_array_mut().unwrap().iter_mut().find(|n|n["title"]=="Top").unwrap();top["dependency_ids"].as_array_mut().unwrap().push(json!(match defect {"empty"=>"","other-topic"=>other_item.id.as_str(),_=>"absent-dependency"}));fs::write(&file,raw.to_string()).unwrap();
  let count=|b:&Arc<AppBootstrap>|{let c=b.db.lock_writer().unwrap();c.query_row("SELECT (SELECT COUNT(*) FROM topics)+(SELECT COUNT(*) FROM entities)+(SELECT COUNT(*) FROM content_revisions)+(SELECT COUNT(*) FROM content_dependencies)+(SELECT COUNT(*) FROM search_fts)",[],|r|r.get::<_,i64>(0)).unwrap()};let before=count(&b);let job=rv7_run_import(&b,file,"rv7-review-dangling-import");assert_eq!(job.state,"failed","{status}/{defect}");assert_eq!(job.error_code.as_deref(),Some("INVALID_PACKAGE"));assert!(job.published_topic_ids.is_empty());assert_eq!(count(&b),before);
 }}
}
