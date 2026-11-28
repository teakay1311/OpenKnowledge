use std::sync::Arc;

use knowledge_desktop_lib::app_services::bootstrap::AppBootstrap;
use knowledge_desktop_lib::app_services::learning_service::LearningService;
use knowledge_desktop_lib::app_services::library_service::LibraryService;
use knowledge_desktop_lib::domain::settings_policy::reserved_system_shortcuts;
use knowledge_desktop_lib::domain::types::TemplatePayload;
use serde_json::json;
use tempfile::tempdir;

#[test]
fn n02_metadata_rev_cas_detects_concurrent_update() {
    let dir = tempdir().unwrap();
    let data = dir.path().join("data");
    let cache = dir.path().join("cache");
    let boot = Arc::new(AppBootstrap::start(&data, &cache).unwrap());
    let gen = boot.db.current_meta().unwrap().generation_id;
    let lib = LibraryService::new(boot);

    let (folder, _) = lib
        .create_folder("w3-f1", Some(&gen), "Thư mục gốc")
        .unwrap();
    assert_eq!(folder.metadata_rev, 1);

    // Window A succeeds with rev=1 -> becomes rev=2
    let (renamed, _) = lib
        .rename_folder("w3-f2", Some(&gen), &folder.id, "Thư mục A", Some(1))
        .unwrap();
    assert_eq!(renamed.metadata_rev, 2);

    // Window B still holds stale rev=1 -> must fail with REVISION_CONFLICT
    let err = lib
        .rename_folder("w3-f3", Some(&gen), &folder.id, "Thư mục B", Some(1))
        .unwrap_err();
    assert_eq!(err.code, "REVISION_CONFLICT");

    // Topic metadata CAS
    let (topic, _) = lib
        .create_topic("w3-t1", Some(&gen), "Chủ đề 1", "Mô tả", Some(folder.id.as_str()))
        .unwrap();
    assert_eq!(topic.metadata_rev, 1);

    let (updated_topic, _) = lib
        .update_topic_metadata("w3-t2", Some(&gen), &topic.id, "Chủ đề A", "Mới", Some(1))
        .unwrap();
    assert_eq!(updated_topic.metadata_rev, 2);

    let err_topic = lib
        .update_topic_metadata("w3-t3", Some(&gen), &topic.id, "Chủ đề B", "Cũ", Some(1))
        .unwrap_err();
    assert_eq!(err_topic.code, "REVISION_CONFLICT");
}

#[test]
fn m14_reserved_shortcuts_include_cmd_equals() {
    let reserved = reserved_system_shortcuts();
    assert!(reserved.contains("⌘ ="));
    assert!(reserved.contains("⌘ +"));
    assert!(reserved.contains("⌘ −"));
}

#[test]
fn qt03_self_assessment_checked_succeeds_after_submit() {
    let dir = tempdir().unwrap();
    let data = dir.path().join("data");
    let cache = dir.path().join("cache");
    let boot = Arc::new(AppBootstrap::start(&data, &cache).unwrap());
    let gen = boot.db.current_meta().unwrap().generation_id;
    let lib = LibraryService::new(boot.clone());
    let learn = LearningService::new(boot);

    let (topic, _) = lib
        .create_topic("qt03-t", Some(&gen), "Chủ đề Q-T03", "Mô tả", None)
        .unwrap();

    let payload: TemplatePayload = serde_json::from_value(json!({
        "template_id": "Q-T03",
        "question": "Giải thích cơ chế CAS?",
        "reference_answer": "So sánh phiên bản trước khi ghi.",
        "criteria": ["Nêu được mục đích CAS"],
        "explanation": "CAS tránh ghi đè mù."
    }))
    .unwrap();
    let (qt03, _) = lib
        .create_practice_entity(
            "qt03-q",
            Some(&gen),
            &topic.id,
            None,
            "Q-T03 CAS",
            &payload,
        )
        .unwrap();
    assert!(!qt03.id.is_empty());

    let (sess, _) = learn
        .start_or_resume_session(
            "qt03-s",
            Some(&gen),
            "topic",
            Some(topic.id.as_str()),
            None,
            "qa",
            "practice",
            None,
            None,
            None,
        )
        .unwrap();
    assert_eq!(sess.items.len(), 1);
    let item_id = sess.items[0].id.clone();

    let ans = json!({ "text": "So sánh phiên bản trước khi cập nhật" });
    let (after_submit, _) = learn
        .submit_qa_answer_checked(
            "qt03-a",
            Some(&gen),
            &sess.id,
            &item_id,
            &ans,
            sess.lease_id.as_deref(),
            Some(sess.session_version),
        )
        .unwrap();
    assert_eq!(after_submit.items[0].phase, "self_compare");

    let (after_assess, _) = learn
        .submit_self_assessment_checked(
            "qt03-sa",
            Some(&gen),
            &after_submit.id,
            &item_id,
            "self_correct",
            after_submit.lease_id.as_deref(),
            Some(after_submit.session_version),
        )
        .unwrap();
    assert_eq!(after_assess.items[0].phase, "self_assessed");
    assert_eq!(
        after_assess.items[0].latest_outcome.as_deref(),
        Some("self_correct")
    );
}
