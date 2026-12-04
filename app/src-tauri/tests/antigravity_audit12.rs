//! Regression guards for the second Antigravity audit (03/12/2026).

use knowledge_desktop_lib::app_services::bootstrap::AppBootstrap;
use knowledge_desktop_lib::app_services::import_service::{ImportService, StartImportPayload};
use knowledge_desktop_lib::app_services::library_service::LibraryService;
use knowledge_desktop_lib::domain::types::SourceLocator;
use knowledge_desktop_lib::infra::extractors::markdown::extract_markdown_str;
use serde_json::json;
use std::sync::Arc;

fn text_block_start(locator: &SourceLocator) -> u64 {
    match locator {
        SourceLocator::TextBlock { start_byte, .. } => *start_byte as u64,
        other => panic!("expected a text block locator, got {other:?}"),
    }
}

#[test]
fn an_oversized_table_after_a_text_line_keeps_the_text_and_its_issue() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let library = LibraryService::new(boot.clone());
    let imports = ImportService::new(boot.clone());

    // The table follows the text line with no blank separator, so the paragraph is not the table start.
    let intro = "Dòng mở đầu không có dòng trống";
    let table = format!("|{}\n|{}\n|{}\n", "h|".repeat(1025), "-|".repeat(1025), "v|".repeat(1025));
    let raw = format!("{intro}\n{table}");
    let table_start = (intro.len() + 1) as u64;

    let doc = extract_markdown_str(&raw, "intro.md").unwrap();
    let leading = doc
        .blocks
        .iter()
        .find(|block| block.normalized_text == intro)
        .expect("the text before the table must survive");
    assert!(leading.unresolved_reason.is_none());
    assert_eq!(text_block_start(&leading.locator), 0);
    let limited: Vec<_> = doc
        .blocks
        .iter()
        .filter(|block| block.unresolved_reason.as_deref() == Some("markdown_table_limit"))
        .collect();
    assert_eq!(limited.len(), 1, "the oversized table must be reported exactly once");
    assert_eq!(text_block_start(&limited[0].locator), table_start);

    let path = dir.path().join("intro.md");
    std::fs::write(&path, &raw).unwrap();
    let handle = imports.register_native_paths(&[path]).remove(0);
    let batch = imports
        .start_import(
            "import-audit12",
            None,
            &StartImportPayload {
                handle_ids: vec![handle.handle_id],
                target_mode: "separate".into(),
                target_folder_id: None,
                target_topic_id: None,
                group_title: None,
            },
        )
        .unwrap()
        .0;
    let job = imports.process_job(&batch.job_ids[0]).unwrap().0;
    assert_eq!(job.state, "partial", "the skipped table must surface as a review issue");
    let topic_id = &job.published_topic_ids[0];
    let detail = library.get_topic_detail(None, topic_id).unwrap();
    let source_id = &detail.sources[0].id;
    let issue = &detail.issues[0];
    assert_eq!(issue.reason_code, "markdown_table_limit");
    let expected = serde_json::to_value(&limited[0].locator).unwrap();
    assert_eq!(
        serde_json::to_value(&issue).unwrap()["source_context"].clone(),
        json!({ "source_version_id": source_id, "locator": expected })
    );
}

#[test]
fn oversized_table_in_list_keeps_one_copy_and_links_to_the_imported_source() {
    let dir = tempfile::tempdir().unwrap();
    let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
    let library = LibraryService::new(boot.clone());
    let imports = ImportService::new(boot);
    let intro = "Một dòng trước bảng";
    let table = format!("  |{}\n  |{}\n  |{}\n", "h|".repeat(1025), "-|".repeat(1025), "v|".repeat(1025));
    let prefix = format!("- Ghi chú\n\n  {intro}\n");
    let raw = format!("{prefix}{table}\n- Sau bảng\n\n| x | y |\n| - | - |\n| 1 | 2 |\n");
    let doc = extract_markdown_str(&raw, "list.md").unwrap();
    let limited: Vec<_> = doc.blocks.iter().filter(|block| {
        block.unresolved_reason.as_deref() == Some("markdown_table_limit")
    }).collect();
    assert_eq!(limited.len(), 1);
    let SourceLocator::TextBlock { start_byte, end_byte, .. } = &limited[0].locator else {
        panic!("expected table byte range");
    };
    assert_eq!(&raw[*start_byte as usize..*end_byte as usize].trim(), &table.trim());
    assert!(doc.blocks.iter().any(|block| block.list_items.iter().any(|item| item.contains(intro))));
    assert_eq!(doc.blocks.iter().map(|block| block.normalized_text.matches(intro).count()).sum::<usize>(), 1);
    assert!(doc.blocks.iter().any(|block| !block.table_rows.is_empty()));

    let path = dir.path().join("list.md");
    std::fs::write(&path, &raw).unwrap();
    let handle = imports.register_native_paths(&[path]).remove(0);
    let (batch, _) = imports.start_import("list-oversized", None, &StartImportPayload {
        handle_ids: vec![handle.handle_id],
        target_mode: "separate".into(),
        target_folder_id: None,
        target_topic_id: None,
        group_title: None,
    }).unwrap();
    let job = imports.process_job(&batch.job_ids[0]).unwrap().0;
    assert_eq!(job.state, "partial");
    let detail = library.get_topic_detail(None, &job.published_topic_ids[0]).unwrap();
    let issues: Vec<_> = detail.issues.iter().filter(|issue| issue.reason_code == "markdown_table_limit").collect();
    assert_eq!(issues.len(), 1);
    assert_eq!(serde_json::to_value(issues[0]).unwrap()["source_context"], json!({
        "source_version_id": detail.sources[0].id,
        "locator": limited[0].locator,
    }));
}

#[test]
fn audited_database_commands_run_off_the_ui_thread() {
    let ipc = include_str!("../src/ipc/mod.rs");
    let lib = include_str!("../src/lib.rs");
    for (source, names) in [(ipc, &[
        "get_task_snapshot",
        "list_folders",
        "create_folder",
        "rename_folder",
        "create_topic",
        "update_topic_metadata",
        "get_delete_topics_impact",
        "load_content_draft",
        "save_content_draft",
        "create_practice_entity",
        "complete_lesson",
        "complete_chapter_summary",
        "reveal_flashcard",
        "grade_flashcard",
        "update_settings",
        "get_delete_knowledge_impact",
        "pause_model_download",
        "record_topic_access",
        "retry_import_job",
        "mark_item_assisted",
        "undo_flashcard_grade",
        "submit_qa_answer",
        "submit_self_assessment",
        "submit_game_action",
        "skip_session_item",
        "finish_or_pause_session",
        "report_content_issue",
        "get_settings_snapshot",
        "save_shortcut",
        "reset_settings",
        "bootstrap_app",
        "release_import_handles",
        "open_data_folder",
        "open_model_folder",
        "request_ai_shutdown",
    ][..]), (lib, &[
        "sync_settings_broadcast",
        "get_notification_permission_status",
        "request_notification_permission",
    ][..])] {
        for name in names {
            let signature = format!("async fn {name}(");
            let body = source
                .split_once(&signature)
                .unwrap_or_else(|| panic!("{name} must be async"))
                .1
                .split_once("\n}")
                .expect("handler end")
                .0;
            assert!(body.contains("run_blocking("), "{name} must dispatch blocking work");
        }
    }
}
