use knowledge_desktop_lib::app_services::bootstrap::AppBootstrap;
use knowledge_desktop_lib::app_services::learning_service::LearningService;
use knowledge_desktop_lib::app_services::library_service::LibraryService;
use knowledge_desktop_lib::domain::settings_policy::validate_shortcut_binding;
use knowledge_desktop_lib::domain::types::TemplatePayload;
use serde_json::json;
use std::{collections::HashMap, sync::Arc};
use knowledge_desktop_lib::app_services::import_service::{ImportService, StartImportPayload};
use knowledge_desktop_lib::infra::backup::{create_backup_archive, validate_restore_archive};
use std::io::{Read, Write};

#[test]
fn markdown_review_opens_only_its_available_source_version() {
    use knowledge_desktop_lib::infra::extractors::markdown::extract_markdown_str;
    use rusqlite::params;

    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let library = LibraryService::new(boot.clone());
    let imports = ImportService::new(boot.clone());
    let raw = format!("# Chapter\n\n## Lesson\n\nSQLite keeps data in a local file.\n\n|{}\n|{}\n|x|\n",
        "h|".repeat(1025), "-|".repeat(1025));
    let path = dir.path().join("review.md");
    std::fs::write(&path, &raw).unwrap();
    let doc = extract_markdown_str(&raw, "review.md").unwrap();
    let block = doc.blocks.iter().find(|block| block.unresolved_reason.as_deref() == Some("markdown_table_limit")).unwrap();
    let handle = imports.register_native_paths(&[path]).remove(0);
    let batch = imports.start_import("import-review", None, &StartImportPayload {
        handle_ids: vec![handle.handle_id], target_mode: "separate".into(),
        target_folder_id: None, target_topic_id: None, group_title: None,
    }).unwrap().0;
    let job = imports.process_job(&batch.job_ids[0]).unwrap().0;
    assert_eq!(job.state, "partial");
    let topic_id = &job.published_topic_ids[0];
    let detail = || library.get_topic_detail(None, topic_id).unwrap();
    let original = detail();
    let source = &original.sources[0].id;
    let issue = &original.issues[0];
    assert_eq!(issue.reason_code, "markdown_table_limit");
    let expected_locator = serde_json::to_value(&block.locator).unwrap();
    let context = |topic: &knowledge_desktop_lib::app_services::library_service::TopicProjection| {
        serde_json::to_value(&topic.issues[0]).unwrap()["source_context"].clone()
    };
    assert_eq!(context(&original), json!({"source_version_id":source,"locator":expected_locator}));
    assert!(issue.old_payload.is_none());

    let stmt = |sql, values| {
        boot.db.lock_writer().unwrap().execute(sql, values).unwrap();
    };
    // Another version of the same filename is attached and appears first.
    {
        let conn = boot.db.lock_writer().unwrap();
        conn.execute(
            "INSERT INTO document_versions(id,blob_sha256,filename,format,byte_length,page_count,is_missing,metadata_json,created_at)
             SELECT 'same-name',blob_sha256,filename,format,byte_length,page_count,is_missing,metadata_json,created_at FROM document_versions WHERE id=?1",
            [source],
        ).unwrap();
        conn.execute(
            "INSERT INTO topic_documents(topic_id,source_version_id,linked_at)
             VALUES (?1,'same-name',9223372036854775807)",
            [topic_id],
        ).unwrap();
    }
    assert_eq!(detail().sources[0].id, "same-name");
    assert_eq!(context(&detail())["source_version_id"], source.as_str());

    stmt("UPDATE review_issues SET old_payload_json=NULL WHERE id=?1", [&issue.id]);
    assert_eq!(context(&detail()), json!({"source_version_id":source}));
    {
        let conn = boot.db.lock_writer().unwrap();
        conn.execute(
            "INSERT INTO coverage_ledger(id,topic_id,source_version_id,block_id,status,reason,updated_at)
             VALUES ('ambiguous-markdown',?1,'same-name',?2,'unresolved','markdown_table_limit',1)",
            params![topic_id,block.id],
        ).unwrap();
        conn.execute("UPDATE topic_documents SET detached_at=1 WHERE source_version_id='same-name'", []).unwrap();
    }
    assert!(context(&detail()).is_null(), "a detached candidate must still count towards ambiguity");
    stmt("DELETE FROM coverage_ledger WHERE id='ambiguous-markdown' AND topic_id=?1", [topic_id]);
    stmt("UPDATE document_versions SET is_missing=1 WHERE id=?1", [source]);
    assert!(context(&detail()).is_null());
    stmt("UPDATE document_versions SET is_missing=0 WHERE id=?1", [source]);
    stmt("UPDATE review_issues SET old_payload_json='{broken' WHERE id=?1", [&issue.id]);
    assert!(context(&detail()).is_null(), "a damaged stored payload must not use legacy lookup");
    stmt("UPDATE review_issues SET old_payload_json=NULL WHERE id=?1", [&issue.id]);
    stmt("DELETE FROM coverage_ledger WHERE source_version_id=?1", [source]);
    assert_eq!(detail().sources.len(), 1);
    assert!(context(&detail()).is_null(), "a lone attached source is not evidence of the link");
}

#[test]
fn flashcard_commands_reject_qa_and_game_without_side_effects() {
    for mode in ["qa", "game"] {
        let dir = tempfile::tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        let lib = LibraryService::new(boot.clone());
        let learning = LearningService::new(boot.clone());
        let (topic, _) = lib.create_topic("topic", None, "Standalone", "", None).unwrap();
        let payload: TemplatePayload = serde_json::from_value(if mode == "qa" {
            json!({"template_id":"Q-T01","question":"Which?","options":[{"id":"a","text":"Alpha"},{"id":"b","text":"Beta"}],"correct_id":"a"})
        } else {
            json!({"template_id":"G-T01","pairs":[{"id":"a","left":"Alpha","right":"First"},{"id":"b","left":"Beta","right":"Second"}]})
        }).unwrap();
        lib.create_practice_entity("item", None, &topic.id, None, "Item", &payload).unwrap();
        let (session, _) = learning.start_or_resume_session("session", None, "topic", Some(&topic.id), None,
            mode, "extra", if mode == "game" { Some("G-T01") } else { None }, None, None).unwrap();
        let before = boot.db.current_meta().unwrap().data_revision;
        let err = learning.reveal_flashcard_checked("wrong-reveal", None, &session.id, &session.items[0].id,
            session.lease_id.as_deref(), Some(session.session_version)).unwrap_err();
        assert_eq!(err.code, "INVALID_INPUT");
        assert_eq!(boot.db.current_meta().unwrap().data_revision, before);
        // Exercise grade independently, even if an old app left the wrong item revealed.
        boot.db.lock_writer().unwrap().execute("UPDATE session_items SET phase='back',first_revealed_at=1 WHERE id=?1", [&session.items[0].id]).unwrap();
        let err = learning.grade_flashcard_checked("wrong-grade", None, &session.id, &session.items[0].id, 3,
            session.lease_id.as_deref(), Some(session.session_version)).unwrap_err();
        assert_eq!(err.code, "INVALID_INPUT");
        assert_eq!(boot.db.current_meta().unwrap().data_revision, before);
        assert_eq!(boot.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM practice_attempts", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }
}

#[test]
fn future_schema_is_rejected_before_initializing_existing_database() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let cache = dir.path().join("cache");
    let boot = AppBootstrap::start(&data, &cache).unwrap();
    let db_path = boot.db.active_root_dir().unwrap().join("database/knowledge.sqlite");
    boot.db.lock_writer().unwrap().execute("UPDATE db_meta SET schema_version=999", []).unwrap();
    drop(boot);
    let error = AppBootstrap::start(&data, &cache).err().expect("future schema must be rejected");
    assert_eq!(error.code, "SCHEMA_UNSUPPORTED");
    let db = rusqlite::Connection::open(db_path).unwrap();
    assert_eq!(db.query_row("SELECT schema_version FROM db_meta", [], |r| r.get::<_, i64>(0)).unwrap(), 999);
}

#[test]
fn shortcut_registry_and_main_key_are_validated() {
    for key in ["⌘Q", "foobar", "⌘ foobar", "⌘ ⇧Q", "F99", "⌘"] {
        assert!(validate_shortcut_binding("nav.search", key, &HashMap::new()).is_err(), "accepted {key}");
    }
    assert!(validate_shortcut_binding("not.an.action", "⌘ J", &HashMap::new()).is_err());
    assert!(validate_shortcut_binding("nav.search", "⌘ J", &HashMap::new()).is_ok());
    assert!(validate_shortcut_binding("nav.search", "F12", &HashMap::new()).is_ok());
}

fn orphan_source(boot: &AppBootstrap) -> (String, std::path::PathBuf) {
    let sha = "a".repeat(64);
    let path = boot.db.active_root_dir().unwrap().join("sources").join(&sha);
    std::fs::write(&path, "orphan source").unwrap();
    let conn = boot.db.lock_writer().unwrap();
    conn.execute("INSERT INTO source_blobs VALUES (?1,?2,13,'gc_pending',1)", rusqlite::params![sha,format!("sources/{sha}")]).unwrap();
    conn.execute("INSERT INTO document_versions(id,blob_sha256,filename,format,byte_length,created_at) VALUES ('doc',?1,'doc.txt','text',13,1)", [&sha]).unwrap();
    conn.execute("INSERT INTO source_references(id,source_version_id,locator_json,created_at) VALUES ('ref','doc','{\"page\":1}',1)", []).unwrap();
    (sha, path)
}

#[test]
fn gc_failed_metadata_commit_does_not_unlink_source() {
    let dir = tempfile::tempdir().unwrap();
    let boot = AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap();
    let (_, path) = orphan_source(&boot);
    boot.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_gc BEFORE UPDATE ON document_versions BEGIN SELECT RAISE(ABORT,'injected commit failure'); END;").unwrap();
    assert!(boot.db.gc_pending_source_blobs(&boot.blobs).is_err());
    assert!(path.exists(), "GC removed file before database commit");
    assert_eq!(boot.db.lock_writer().unwrap().query_row("SELECT is_missing FROM document_versions", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn gc_finalize_failure_retains_recoverable_marker_and_missing_references() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let cache = dir.path().join("cache");
    let boot = AppBootstrap::start(&data, &cache).unwrap();
    let (_, path) = orphan_source(&boot);
    boot.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_gc_finalize BEFORE DELETE ON source_blobs BEGIN SELECT RAISE(ABORT,'injected finalize failure'); END;").unwrap();
    assert!(boot.db.gc_pending_source_blobs(&boot.blobs).is_err());
    let conn = boot.db.lock_writer().unwrap();
    assert_eq!(conn.query_row("SELECT is_missing FROM document_versions", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert_eq!(conn.query_row("SELECT availability FROM source_references", [], |r| r.get::<_, String>(0)).unwrap(), "missing");
    assert_eq!(conn.query_row("SELECT state FROM source_blobs", [], |r| r.get::<_, String>(0)).unwrap(), "gc_pending");
    assert!(!path.exists());
    conn.execute_batch("DROP TRIGGER fail_gc_finalize").unwrap();
    drop(conn); drop(boot);
    let restarted = AppBootstrap::start(&data, &cache).unwrap();
    assert_eq!(restarted.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM source_blobs", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn search_pages_use_stable_snapshot_real_recents_and_safe_breadcrumbs() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let lib = LibraryService::new(boot.clone());
    for i in 0..25 { lib.create_topic(&format!("topic-{i}"), None, &format!("Zebra {i:02}"), "", None).unwrap(); }
    let (_, first) = lib.search_page(None, "zebra", 20, None).unwrap();
    assert_eq!(first.items.len(), 20);
    let (_, second) = lib.search_page(None, "zebra", 20, first.next_cursor.as_ref()).unwrap();
    assert_eq!(second.items.len(), 5);
    assert!(second.next_cursor.is_none());
    assert!(!second.items.iter().any(|r| first.items.iter().any(|x| x.entity_id == r.entity_id)));
    let wrong_query = lib.search_page(None, "other", 20, first.next_cursor.as_ref()).unwrap_err();
    assert_eq!(wrong_query.code, "SEARCH_CURSOR_STALE");
    assert!(lib.search_page(None, "", 20, None).unwrap().1.items.is_empty());
    boot.db.lock_writer().unwrap().execute("INSERT INTO topic_access(topic_id,last_access_at,interaction_seq) VALUES (?1,1,1)", [&second.items[0].topic_id]).unwrap();
    assert_eq!(lib.search_page(None, "", 20, None).unwrap().1.items[0].entity_id, second.items[0].topic_id);
    let (unicode, _) = lib.create_topic("unicode", None, "Định nghĩa 😀 dữ liệu", "", None).unwrap();
    assert_eq!(lib.search_page(None, "zebra", 20, first.next_cursor.as_ref()).unwrap_err().code, "SEARCH_CURSOR_STALE");
    let hits = lib.search(None, "dinh", 20).unwrap();
    let hit = hits.iter().find(|h| h.entity_id == unicode.id).unwrap();
    assert_eq!(hit.snippet.as_ref().unwrap().matches[0], [0, 4]);
    assert!(hit.system_title.is_none());
    let payload: TemplatePayload = serde_json::from_value(json!({"template_id":"Q-T01","question":"Which?","options":[{"id":"a","text":"Secret"},{"id":"b","text":"Other"}],"correct_id":"a"})).unwrap();
    let (practice, _) = lib.create_practice_entity("practice", None, &unicode.id, None, "Zebra question", &payload).unwrap();
    let hit = lib.search_page(None, "zebra", 50, None).unwrap().1.items.into_iter().find(|h| h.entity_id == practice.id).unwrap();
    assert_eq!(hit.template_id.as_deref(), Some("Q-T01"));
    assert_eq!(hit.subtitle, unicode.title);
    assert!(!hit.snippet.unwrap().text.contains("Secret"));
}

fn imported_source(boot: &Arc<AppBootstrap>, dir: &std::path::Path) -> String {
    let svc = ImportService::new(boot.clone());
    let path = dir.join("source.md");
    std::fs::write(&path, "# Chapter\n## Lesson\nPrompt là chỉ dẫn giúp mô hình tạo đầu ra phù hợp với yêu cầu.\n\nContext là thông tin nền giúp mô hình hiểu đúng yêu cầu của người sử dụng.\n").unwrap();
    let handles = svc.register_native_paths(&[path]);
    let (batch, _) = svc.start_import("source-import", None, &StartImportPayload { handle_ids: vec![handles[0].handle_id.clone()], target_mode: "separate".into(), target_folder_id: None, target_topic_id: None, group_title: None }).unwrap();
    svc.process_job(&batch.job_ids[0]).unwrap().0.published_topic_ids[0].clone()
}

#[test]
fn restore_checks_sources_held_only_by_current_revision_references() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let topic = imported_source(&boot, dir.path());
    boot.db.lock_writer().unwrap().execute("UPDATE topic_documents SET detached_at=1 WHERE topic_id=?1", [&topic]).unwrap();
    let original = dir.path().join("full.knowledgebackup");
    create_backup_archive(&boot, &original, "manual", false).unwrap();
    validate_restore_archive(&original).unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(original).unwrap()).unwrap();
    let stripped = dir.path().join("missing.knowledgebackup");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&stripped).unwrap());
    let mut removed = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().to_string();
        if name.starts_with("sources/") { removed += 1; continue; }
        let mut bytes = Vec::new(); entry.read_to_end(&mut bytes).unwrap();
        if name == "manifest.json" {
            let mut manifest: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            manifest["entries"].as_array_mut().unwrap().retain(|e| !e["relative_path"].as_str().unwrap().starts_with("sources/"));
            bytes = serde_json::to_vec(&manifest).unwrap();
        }
        writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();assert!(removed > 0);
    assert_eq!(validate_restore_archive(&stripped).unwrap_err().code, "RESTORE_INVALID");
}

#[test]
fn safety_backup_snapshot_is_standalone_after_marking_a_missing_blob() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    imported_source(&boot, dir.path());
    let sha: String = boot.db.lock_writer().unwrap().query_row("SELECT blob_sha256 FROM document_versions LIMIT 1", [], |r| r.get(0)).unwrap();
    std::fs::remove_file(boot.db.active_root_dir().unwrap().join("sources").join(sha)).unwrap();
    let archive_path = dir.path().join("safety.knowledgebackup");
    create_backup_archive(&boot, &archive_path, "safety", false).unwrap();
    validate_restore_archive(&archive_path).unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(archive_path).unwrap()).unwrap();
    let mut bytes = Vec::new();archive.by_name("database/snapshot.sqlite").unwrap().read_to_end(&mut bytes).unwrap();
    let standalone = dir.path().join("standalone.sqlite");std::fs::write(&standalone, bytes).unwrap();
    let connection = rusqlite::Connection::open(standalone).unwrap();
    assert_eq!(connection.query_row("SELECT is_missing FROM document_versions LIMIT 1", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert_eq!(connection.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
}

#[test]
fn safety_restore_rejects_an_archive_that_keeps_a_ready_blob_but_drops_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    imported_source(&boot, dir.path());
    let original = dir.path().join("safety-source.knowledgebackup");
    create_backup_archive(&boot, &original, "safety", false).unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(original).unwrap()).unwrap();
    let stripped = dir.path().join("safety-without-source.knowledgebackup");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&stripped).unwrap());
    let mut removed = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().to_string();
        if name.starts_with("sources/") { removed += 1; continue; }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();
    archive = zip::ZipArchive::new(std::fs::File::open(&stripped).unwrap()).unwrap();
    let mut manifest: serde_json::Value = {
        let mut bytes = Vec::new();
        archive.by_name("manifest.json").unwrap().read_to_end(&mut bytes).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    };
    manifest["entries"].as_array_mut().unwrap().retain(|e| !e["relative_path"].as_str().unwrap().starts_with("sources/"));
    let rewritten = dir.path().join("safety-missing-source.knowledgebackup");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&rewritten).unwrap());
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        if name == "manifest.json" { bytes = serde_json::to_vec(&manifest).unwrap(); }
        writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();
    assert!(removed > 0);
    assert_eq!(validate_restore_archive(&rewritten).unwrap_err().code, "RESTORE_INVALID");
}

#[test]
fn matching_compiler_keeps_a_valid_pair_after_a_rejected_duplicate() {
    let doc = knowledge_desktop_lib::infra::extractors::markdown::extract_markdown_str(
        "# Chapter\n## Terms\nAlpha là định nghĩa chung được dùng để minh họa thuật ngữ đầu tiên.\n\nBeta là định nghĩa chung được dùng để minh họa thuật ngữ đầu tiên.\n\nBeta là định nghĩa khác dùng cho thuật ngữ thứ hai trong chương này.\n", "terms.md").unwrap();
    let topic = knowledge_desktop_lib::domain::knowledge_engine::synthesize_rule_first(&doc);
    let matching = topic.games.iter().find(|g| g.payload.template_id() == "G-T01").expect("two valid pairs must produce Matching");
    let payload = serde_json::to_value(&matching.payload).unwrap();
    assert_eq!(payload["pairs"].as_array().unwrap().len(), 2);
}

#[test]
fn system_title_provenance_survives_user_edits_and_duplication_without_rewriting_titles() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let topic = imported_source(&boot, dir.path());
    let lib = LibraryService::new(boot.clone());
    let projection = lib.get_topic_detail_with_mode(None, &topic, true).unwrap();
    let question = projection.entities.iter().find(|e| e.template_id.as_deref() == Some("Q-T01")).unwrap();
    assert!(question.system_title.is_some());
    let payload: TemplatePayload = serde_json::from_value(question.payload.clone()).unwrap();
    let custom = format!("Trắc nghiệm: Tiêu đề của tôi — {}", question.title);
    lib.publish_content_revision("rename-question", None, &question.id, &custom, &payload).unwrap();
    lib.publish_content_revision("restore-original-title", None, &question.id, &question.title, &payload).unwrap();
    let edited = lib.get_topic_detail_with_mode(None, &topic, true).unwrap();
    assert!(edited.entities.iter().find(|e| e.id == question.id).unwrap().system_title.is_none());
    let (copy, _) = lib.duplicate_topic("copy-topic", None, &topic, Some("Copied"), None).unwrap();
    let copied = lib.get_topic_detail_with_mode(None, &copy.id, true).unwrap();
    let copied_question = copied.entities.iter().find(|e| e.title == question.title).unwrap();
    assert!(copied_question.system_title.is_none(), "copy must not promote a user-edited title back into a system label");
    assert_eq!(copied_question.title, question.title);
}

#[test]
fn navigation_pause_receipt_replay_preserves_time_queue_and_other_session() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let lib = LibraryService::new(boot.clone());
    let learning = LearningService::new(boot.clone());
    let (topic, _) = lib.create_topic("nav-topic", None, "QA", "", None).unwrap();
    let card: TemplatePayload = serde_json::from_value(json!({"template_id":"F-T02","term":"Term","definition":"Definition"})).unwrap();
    let question: TemplatePayload = serde_json::from_value(json!({"template_id":"Q-T01","question":"Which?","options":[{"id":"a","text":"Alpha"},{"id":"b","text":"Beta"}],"correct_id":"a"})).unwrap();
    lib.create_practice_entity("nav-card", None, &topic.id, None, "Card", &card).unwrap();
    lib.create_practice_entity("nav-question", None, &topic.id, None, "Question", &question).unwrap();
    let (old, _) = learning.start_or_resume_session("nav-start", None, "topic", Some(&topic.id), None, "flashcard", "new", None, None, None).unwrap();
    let generation = boot.db.current_meta().unwrap().generation_id;
    // Simulate a lost reply after this transaction commits.
    let (paused, _) = learning.finish_or_pause_session_checked("nav-pause", Some(&generation), &old.id, false, 5000, old.lease_id.as_deref(), Some(old.session_version)).unwrap();
    assert_eq!(paused.active_duration_ms, 5000);
    let (other, _) = learning.start_or_resume_session("nav-other", None, "topic", Some(&topic.id), None, "qa", "practice", None, None, None).unwrap();
    let before = boot.db.current_meta().unwrap();
    let (replay, events) = learning.finish_or_pause_session_checked("nav-pause", Some(&generation), &old.id, false, 5000, old.lease_id.as_deref(), Some(old.session_version)).unwrap();
    assert_eq!(replay.active_duration_ms, 5000); assert!(events.is_empty());
    assert_eq!(boot.db.current_meta().unwrap().data_revision, before.data_revision);
    assert_eq!(replay.items.iter().map(|i| &i.id).collect::<Vec<_>>(), old.items.iter().map(|i| &i.id).collect::<Vec<_>>());
    let conn = boot.db.lock_writer().unwrap();
    let (status, duration, lease): (String,i64,Option<String>) = conn.query_row("SELECT status,active_duration_ms,lease_id FROM learning_sessions WHERE id=?1", [&other.id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(status,"active"); assert_eq!(duration,0); assert_eq!(lease,other.lease_id);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM operation_log WHERE request_id='nav-pause'", [], |r|r.get::<_,i64>(0)).unwrap(),1);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM practice_attempts", [], |r|r.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r|r.get::<_,String>(0)).unwrap(),"ok");
    let mut statement=conn.prepare("PRAGMA foreign_key_check").unwrap();assert!(!statement.exists([]).unwrap());
    println!("NAV_RECEIPT old_ms=5000 other_ms=0 receipt_count=1 queue_unchanged=true integrity=ok");
}
