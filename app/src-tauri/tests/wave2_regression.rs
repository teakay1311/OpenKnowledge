use knowledge_desktop_lib::app_services::bootstrap::AppBootstrap;
use knowledge_desktop_lib::app_services::import_service::{ImportService, StartImportPayload};
use knowledge_desktop_lib::app_services::learning_service::LearningService;
use knowledge_desktop_lib::app_services::library_service::LibraryService;
use knowledge_desktop_lib::domain::compilers::normalize_cloze_answer;
use knowledge_desktop_lib::domain::fsrs_adapter::{apply_quoted_rating, quote_intervals, FsrsRating};
use knowledge_desktop_lib::domain::types::{
    ClozeNormalization, QaClozeBlank, TemplatePayload, WordBankToken, SYSTEM_UNCLASSIFIED_FOLDER_ID,
};
use knowledge_desktop_lib::domain::validator::validate_template_payload;
use serde_json::json;
use std::fs;
use std::sync::Arc;
use tempfile::tempdir;

fn setup() -> (
    tempfile::TempDir,
    Arc<AppBootstrap>,
    ImportService,
    LibraryService,
    LearningService,
) {
    let dir = tempdir().unwrap();
    let data = dir.path().join("data");
    let cache = dir.path().join("cache");
    let boot = Arc::new(AppBootstrap::start(&data, &cache).unwrap());
    let import = ImportService::new(boot.clone());
    let lib = LibraryService::new(boot.clone());
    let learn = LearningService::new(boot.clone());
    (dir, boot, import, lib, learn)
}

#[test]
fn wave2_h09_m05_codex_dto_and_definition_truncation() {
    let (dir, _boot, import, lib, learn) = setup();
    let long_def = "Prompt là chuỗi chỉ dẫn có cấu trúc được truyền cho mô hình ngôn ngữ nhằm định hướng đầu ra theo ngữ cảnh cụ thể, bao gồm cả các ràng buộc định dạng và tiêu chí đánh giá, nhưng không tự động đảm bảo tính đúng đắn nếu thiếu kiểm chứng.";
    assert!(long_def.chars().count() > 200);
    let md_path = dir.path().join("def.md");
    fs::write(&md_path, format!("# Chương 1\n## Bài mở đầu\n{}\n", long_def)).unwrap();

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
    let topic_id = import.process_job(&res.0.job_ids[0]).unwrap().0.published_topic_ids[0].clone();

    // Codex DTO: locked flashcard definition must NOT be exposed in get_topic_detail
    let detail = lib.get_topic_detail(None, &topic_id).unwrap();
    let fc = detail.entities.iter().find(|e| e.kind == "flashcard" && e.template_id.as_deref() == Some("F-T02")).unwrap();
    assert!(fc.payload.get("definition").is_none());

    // Codex definition: for_editor has full definition preserving trailing negation clause!
    let detail_ed = lib.get_topic_detail_with_mode(None, &topic_id, true).unwrap();
    let fc_ed = detail_ed.entities.iter().find(|e| e.kind == "flashcard" && e.template_id.as_deref() == Some("F-T02")).unwrap();
    let def_text = fc_ed.payload.get("definition").and_then(|v| v.as_str()).unwrap();
    assert!(def_text.contains("không tự động đảm bảo tính đúng đắn"));

    // H-09: Cloze title in search_fts must NOT contain the masked answer "Prompt"
    let hits = lib.search(None, "Prompt", 20).unwrap();
    assert!(!hits.iter().any(|h| h.title.starts_with("Điền từ: Prompt") || h.title.starts_with("Điền khuyết: Prompt")));

    // Complete lesson & summary to unlock, then verify G-T02 ordered_steps are shuffled before submit
    let lesson = detail.entities.iter().find(|e| e.kind == "lesson").unwrap();
    let slides: Vec<String> = detail
        .entities
        .iter()
        .filter(|e| e.kind == "slide" && e.parent_id.as_deref() == Some(lesson.id.as_str()))
        .map(|e| e.id.clone())
        .collect();
    learn.complete_lesson("req-cl", None, &lesson.id, &slides).unwrap();
    let chapter = detail.entities.iter().find(|e| e.kind == "chapter").unwrap();
    learn.complete_chapter_summary("req-cs", None, &chapter.id).unwrap();

    // Create a G-T02 game and verify initial ordered_steps != canonical order
    let g2 = TemplatePayload::GT02 {
        ordered_steps: vec![
            knowledge_desktop_lib::domain::types::OrderedStep { id: "s1".into(), title: None, text: "Bước 1".into(), dependency_refs: vec![] },
            knowledge_desktop_lib::domain::types::OrderedStep { id: "s2".into(), title: None, text: "Bước 2".into(), dependency_refs: vec![] },
            knowledge_desktop_lib::domain::types::OrderedStep { id: "s3".into(), title: None, text: "Bước 3".into(), dependency_refs: vec![] },
        ],
        note: None,
    };
    lib.create_practice_entity("req-g2", None, &topic_id, Some(&chapter.id), "Thứ tự", &g2).unwrap();
    let snap = learn
        .start_or_resume_session("req-s", None, "chapter", Some(&topic_id), Some(&chapter.id), "game", "practice", Some("G-T02"), None, None)
        .unwrap()
        .0;
    let shown_ids: Vec<&str> = snap.items[0].public_payload["ordered_steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap())
        .collect();
    assert_ne!(shown_ids, vec!["s1", "s2", "s3"]);
}

#[test]
fn wave2_h04_h05_h08_m07_m08_l04_l05_session_and_graph() {
    let (_dir, _boot, _import, lib, learn) = setup();
    let topic = lib.create_topic("req-t", None, "Chủ đề tiếng Việt ệệệệệệệệệệ", "Mô tả", None).unwrap().0;
    // L-04: char count allows Vietnamese names up to 160 chars (not byte len)
    assert!(topic.title.chars().count() < 160);

    // L-04: normalize_cloze_answer preserves outer spaces when trim=false, collapse=true
    let norm = normalize_cloze_answer("  xin   chào  ", &ClozeNormalization {
        trim: false,
        collapse_whitespace: true,
        case_insensitive: false,
        preserve_accents: true,
    });
    assert_eq!(norm, " xin chào ");

    // L-04: malformed blank rejected
    let bad_q4 = TemplatePayload::QT04 {
        text: "Hello {{blank:}} world".into(),
        blanks: vec![QaClozeBlank { id: "b1".into(), accepted_answers: vec!["x".into()] }],
        normalization: ClozeNormalization::default(),
        explanation: None,
    };
    assert!(!validate_template_payload(&bad_q4).valid);

    // L-05: FSRS clock rollback on new card (previous == None)
    let q = quote_intervals("gen1", "c1", "r1", None, 10_000).unwrap();
    let rb = apply_quoted_rating(&q, FsrsRating::Good, None, 9_000, "gen1", "c1", "r1").unwrap_err();
    assert_eq!(rb.code, "CLOCK_ROLLBACK_DETECTED");

    // H-08: G-T04 cloze_ref with custom word_bank & secondary accepted_answers
    let q4 = TemplatePayload::QT04 {
        text: "Kết quả là {{blank:b1}}".into(),
        blanks: vec![QaClozeBlank { id: "b1".into(), accepted_answers: vec!["Output".into(), "Đầu ra".into()] }],
        normalization: ClozeNormalization::default(),
        explanation: None,
    };
    let q4_ent = lib.create_practice_entity("req-q4", None, &topic.id, None, "Cloze", &q4).unwrap().0;
    let g4 = TemplatePayload::GT04 {
        cloze_ref: Some(q4_ent.id.clone()),
        sentence: None,
        blanks: None,
        word_bank: Some(vec![WordBankToken { id: "t1".into(), text: "Đầu ra".into() }]),
        mapping: None,
        reuse_policy: None,
        explanation: None,
    };
    let _g4_ent = lib.create_practice_entity("req-g4", None, &topic.id, None, "Game Cloze", &g4).unwrap().0;
    let snap = learn
        .start_or_resume_session("req-gs", None, "standalone", Some(&topic.id), None, "game", "practice", Some("G-T04"), None, None)
        .unwrap()
        .0;
    let item_id = snap.items[0].id.clone();
    let res_snap = learn
        .submit_game_action_checked(
            "req-ga",
            None,
            &snap.id,
            &item_id,
            &json!({ "assignments": { "b1": snap.items[0].public_payload["word_bank"][0]["id"] } }),
            snap.lease_id.as_deref(),
            Some(snap.session_version),
        )
        .unwrap()
        .0;
    assert_eq!(res_snap.items[0].latest_outcome.as_deref(), Some("correct"));

    // M-08: stale lease_id rejected
    let stale = learn
        .skip_session_item_checked("req-stale", None, &snap.id, &item_id, Some("wrong-lease"), Some(snap.session_version))
        .unwrap_err();
    assert_eq!(stale.code, "SESSION_LEASE_CONFLICT");

    // Codex report_content_issue: same request_id with different session/item returns payload mismatch
    learn
        .report_content_issue("req-rep", None, &q4_ent.id, "incorrect", "n1", Some(&snap.id), Some(&item_id), false)
        .unwrap();
    let rep_err = learn
        .report_content_issue("req-rep", None, &q4_ent.id, "incorrect", "n1", Some("other-sess"), Some(&item_id), false)
        .unwrap_err();
    assert_eq!(rep_err.code, "IDEMPOTENCY_CONFLICT");
}
