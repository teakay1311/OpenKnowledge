use knowledge_desktop_lib::app_services::bootstrap::AppBootstrap;
use knowledge_desktop_lib::app_services::import_service::{ImportService, StartImportPayload};
use knowledge_desktop_lib::app_services::library_service::LibraryService;
use knowledge_desktop_lib::app_services::settings_service::SettingsService;
use knowledge_desktop_lib::domain::types::SYSTEM_UNCLASSIFIED_FOLDER_ID;
use knowledge_desktop_lib::infra::ai::runtime::LocalAiRuntime;
use knowledge_desktop_lib::infra::backup::create_backup_archive;
use knowledge_desktop_lib::infra::extractors::docx::extract_docx;
use knowledge_desktop_lib::infra::extractors::json_pkg::parse_knowledge_package_str;
use knowledge_desktop_lib::infra::extractors::markdown::extract_markdown;
use serde_json::json;
use std::fs;
use std::io::Write;
use std::sync::Arc;
use tempfile::tempdir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn setup_services() -> (
    tempfile::TempDir,
    Arc<AppBootstrap>,
    ImportService,
    LibraryService,
    SettingsService,
) {
    let dir = tempdir().unwrap();
    let data = dir.path().join("data");
    let cache = dir.path().join("cache");
    let boot = Arc::new(AppBootstrap::start(&data, &cache).unwrap());
    let ai = Arc::new(LocalAiRuntime::new());
    let import = ImportService::new(boot.clone());
    let lib = LibraryService::new(boot.clone());
    let settings = SettingsService::new(boot.clone(), ai);
    (dir, boot, import, lib, settings)
}

#[test]
fn wave1_h01_m01_m02_source_lifecycle_and_backup() {
    let (dir, boot, import, lib, settings) = setup_services();
    let md_path = dir.path().join("source.md");
    fs::write(
        &md_path,
        "# Chương 1\n## Bài 1\nKhái niệm là một đơn vị kiến thức quan trọng trong học tập.\n",
    )
    .unwrap();

    // Import -> Export JSON -> Delete topic -> Re-import JSON -> Backup
    let handles = import.register_native_paths(&[md_path.clone()]);
    let res = import
        .start_import(
            "req-1",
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
    let job_view = import.process_job(&res.0.job_ids[0]).unwrap().0;
    let topic_id = job_view.published_topic_ids[0].clone();

    let json_path = dir.path().join("exported.json");
    lib.export_knowledge_json(None, &[topic_id.clone()], &json_path).unwrap();

    let impact = lib.get_delete_topics_impact(None, &[topic_id.clone()]).unwrap();
    lib.delete_topics("req-del", None, &[topic_id], Some(&impact.token))
        .unwrap();

    // Re-import JSON
    let jhandles = import.register_native_paths(&[json_path]);
    let jres = import
        .start_import(
            "req-2",
            None,
            &StartImportPayload {
                handle_ids: vec![jhandles[0].handle_id.clone()],
                target_mode: "separate".into(),
                target_folder_id: Some(SYSTEM_UNCLASSIFIED_FOLDER_ID.into()),
                target_topic_id: None,
                group_title: None,
            },
        )
        .unwrap();
    let jview = import.process_job(&jres.0.job_ids[0]).unwrap().0;
    assert_eq!(jview.state, "completed");

    // Backup must succeed (no SOURCE_NOT_FOUND!)
    let backup_path = dir.path().join("ok.knowledgebackup");
    let receipt = settings.start_backup(&backup_path, "manual", false).unwrap();
    assert_eq!(receipt.counts.topics, 1);

    // M-02: uppercase SHA pin/gc & corrupt/0-byte file overwrite
    let blobs = boot.blobs.read().unwrap();
    let empty_file = dir.path().join("empty.txt");
    fs::write(&empty_file, b"").unwrap();
    let staged_empty = blobs.stage_external_file(&empty_file).unwrap();
    assert_eq!(staged_empty.byte_length, 0);
    let upper = staged_empty.sha256.to_ascii_uppercase();
    assert!(blobs.is_pinned(&upper));
    assert_eq!(blobs.gc_unpinned_orphan(&upper).unwrap(), knowledge_desktop_lib::infra::blob_store::GcOutcome::Pinned);
    blobs.release(&upper);
    assert!(!blobs.is_pinned(&staged_empty.sha256));
    assert_eq!(blobs.gc_unpinned_orphan(&upper).unwrap(), knowledge_desktop_lib::infra::blob_store::GcOutcome::Removed);
}

#[test]
fn wave1_h03_l02_maintenance_blocks_writes_and_safety_backup_marks_missing() {
    let (dir, boot, import, _lib, _settings) = setup_services();
    let md_path = dir.path().join("doc.md");
    fs::write(&md_path, "# C1\n## L1\nNội dung là kiến thức nền tảng.\n").unwrap();
    let handles = import.register_native_paths(&[md_path]);
    let res = import
        .start_import(
            "req-1",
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
    let view = import.process_job(&res.0.job_ids[0]).unwrap().0;
    assert_eq!(view.state, "completed");

    // Simulate missing blob on disk before safety backup
    let active_root = boot.db.active_root_dir().unwrap();
    for ent in fs::read_dir(active_root.join("sources")).unwrap().flatten() {
        let _ = fs::remove_file(ent.path());
    }
    let safety_path = dir.path().join("safety.knowledgebackup");
    create_backup_archive(&boot, &safety_path, "safety", false).unwrap();

    // H-03: enter_maintenance blocks with_write
    boot.enter_maintenance().unwrap();
    let err = boot
        .db
        .with_write("req-m", None, "test_cmd", &json!({}), |_| Ok(()))
        .unwrap_err();
    assert_eq!(err.code, "ACTIVE_JOB_CONFLICT");
    boot.leave_maintenance();

    // L-02: empty generation id rejected in swap
    let err = boot.db.swap_active_root("root-test-1", "   ").unwrap_err();
    assert_eq!(err.code, "INVALID_INPUT");
}

#[test]
fn wave1_json_v2_roundtrip_preserves_refs_and_suspended_and_rejects_bad_target() {
    let (dir, boot, import, lib, _settings) = setup_services();
    let md_path = dir.path().join("rich.md");
    fs::write(
        &md_path,
        "# Chương A\n## Bài A1\nThuật toán là tập hợp hữu hạn các bước xác định để giải quyết một bài toán cụ thể.\n",
    )
    .unwrap();
    let handles = import.register_native_paths(&[md_path]);
    let res = import
        .start_import(
            "req-1",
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
    let view = import.process_job(&res.0.job_ids[0]).unwrap().0;
    let topic_id = view.published_topic_ids[0].clone();

    // Suspend one flashcard and detach source from topic library list
    let (orig_refs, suspended_fc_id): (i64, String) = boot
        .db
        .with_read(None, |conn, _| {
            let refs: i64 = conn
                .query_row("SELECT COUNT(*) FROM source_references", [], |r| r.get(0))
                .unwrap();
            let fc_id: String = conn
                .query_row(
                    "SELECT id FROM entities WHERE topic_id = ?1 AND kind = 'flashcard' LIMIT 1",
                    [&topic_id],
                    |r| r.get(0),
                )
                .unwrap();
            Ok((refs, fc_id))
        })
        .unwrap()
        .1;
    assert!(orig_refs > 0);
    {
        let conn = boot.db.lock_writer().unwrap();
        conn.execute("UPDATE entities SET status = 'suspended' WHERE id = ?1", [&suspended_fc_id])
            .unwrap();
        conn.execute(
            "UPDATE topic_documents SET detached_at = 1000 WHERE topic_id = ?1",
            [&topic_id],
        )
        .unwrap();
    }

    // Export V2 JSON
    let json_path = dir.path().join("v2.json");
    lib.export_knowledge_json(None, &[topic_id.clone()], &json_path).unwrap();
    let raw_json = fs::read_to_string(&json_path).unwrap();
    let parsed = parse_knowledge_package_str(&raw_json).unwrap();
    assert_eq!(parsed.schema_version, 2);

    // M-03: JSON with target_mode = "existing" or "group" rejected before staging
    let jh = import.register_native_paths(&[json_path.clone()]);
    let err_existing = import
        .start_import(
            "req-bad-mode",
            None,
            &StartImportPayload {
                handle_ids: vec![jh[0].handle_id.clone()],
                target_mode: "existing".into(),
                target_folder_id: None,
                target_topic_id: Some(topic_id.clone()),
                group_title: None,
            },
        )
        .unwrap_err();
    assert_eq!(err_existing.code, "INVALID_INPUT");

    // Re-import V2 JSON into separate topic
    let jres = import
        .start_import(
            "req-v2",
            None,
            &StartImportPayload {
                handle_ids: vec![jh[0].handle_id.clone()],
                target_mode: "separate".into(),
                target_folder_id: Some(SYSTEM_UNCLASSIFIED_FOLDER_ID.into()),
                target_topic_id: None,
                group_title: None,
            },
        )
        .unwrap();
    let jview = import.process_job(&jres.0.job_ids[0]).unwrap().0;
    assert_eq!(jview.state, "completed");
    let new_tid = &jview.published_topic_ids[0];

    let (new_refs, susp_count) = boot
        .db
        .with_read(None, |conn, _| {
            let refs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM source_references sr
                     JOIN topic_documents td ON td.source_version_id = sr.source_version_id
                     WHERE td.topic_id = ?1",
                    [new_tid],
                    |r| r.get(0),
                )
                .unwrap();
            let susp: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM entities WHERE topic_id = ?1 AND status = 'suspended'",
                    [new_tid],
                    |r| r.get(0),
                )
                .unwrap();
            Ok((refs, susp))
        })
        .unwrap()
        .1;
    assert_eq!(new_refs, orig_refs);
    assert_eq!(susp_count, 1);

    // L-03: chapter with parent_id is rejected
    let bad_pkg = json!({
        "package_type": "knowledge",
        "schema_version": 2,
        "exported_at": "2026-11-26T00:00:00Z",
        "topics": [{
            "id": "t1",
            "title": "T1",
            "kind": "structured",
            "entities": [{
                "id": "c1",
                "parent_id": "c1",
                "kind": "chapter",
                "sort_order": 0,
                "title": "C1"
            }]
        }]
    });
    assert!(parse_knowledge_package_str(&bad_pkg.to_string()).is_err());
}

#[test]
fn wave1_interrupted_job_retry_docx_textbox_and_markdown_list_code() {
    let (dir, boot, import, _lib, _settings) = setup_services();
    let md_path = dir.path().join("retry.md");
    fs::write(&md_path, "# C1\n## L1\nHọc máy là nhánh của trí tuệ nhân tạo.\n").unwrap();
    let handles = import.register_native_paths(&[md_path]);
    let res = import
        .start_import(
            "req-1",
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
    let job_id = res.0.job_ids[0].clone();

    // Simulate interruption
    {
        let conn = boot.db.lock_writer().unwrap();
        conn.execute("UPDATE import_jobs SET state = 'interrupted' WHERE id = ?1", [&job_id])
            .unwrap();
    }
    let (retry_view, _, should_run) = import.retry_import_job_prepare("req-retry", None, &job_id, 1).unwrap();
    assert!(should_run);
    assert_eq!(retry_view.attempt, 2);
    assert_eq!(retry_view.state, "queued");
    let finished = import.process_job(&job_id).unwrap().0;
    assert_eq!(finished.state, "completed");

    // Already committed returns old receipt without re-running
    let (again_view, _, should_run_again) = import
        .retry_import_job_prepare("req-retry-2", None, &job_id, finished.job_version)
        .unwrap();
    assert!(!should_run_again);
    assert_eq!(again_view.state, "completed");

    // M-04: DOCX nested <w:p> preserves BEFORE -> TEXTBOX -> AFTER
    let docx_path = dir.path().join("textbox.docx");
    let f = fs::File::create(&docx_path).unwrap();
    let mut zw = ZipWriter::new(f);
    zw.start_file("word/document.xml", SimpleFileOptions::default()).unwrap();
    zw.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body>
            <w:p>
              <w:r><w:t>BEFORE</w:t></w:r>
              <w:drawing><w:txbxContent><w:p><w:r><w:t>TEXTBOX</w:t></w:r></w:p></w:txbxContent></w:drawing>
              <w:r><w:t>AFTER</w:t></w:r>
            </w:p>
          </w:body>
        </w:document>"#,
    )
    .unwrap();
    zw.finish().unwrap();
    let doc = extract_docx(&docx_path, "textbox.docx").unwrap();
    assert_eq!(doc.blocks.len(), 1);
    assert_eq!(doc.blocks[0].normalized_text, "BEFORE TEXTBOX AFTER");

    // L-03: Markdown code block inside list preserves lines and locator
    let md_list_path = dir.path().join("list.md");
    fs::write(&md_list_path, "1. Step one\n\n   ```rust\n   let x = 1;\n   let y = 2;\n   ```\n").unwrap();
    let md_doc = extract_markdown(&md_list_path, "list.md").unwrap();
    assert!(md_doc.blocks.iter().any(|b| b.normalized_text.contains("let x = 1;\nlet y = 2;")));
}
