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
fn seed(boot:&Arc<AppBootstrap>,dir:&Path)->String {let p=dir.join("seed.md");fs::write(&p,"# Chương A\n## Bài A\nThuật toán là tập hợp hữu hạn các bước xử lý có thứ tự để giải quyết bài toán.\n").unwrap();import_one(boot,"seed",&p)}
fn boot(dir:&Path)->Arc<AppBootstrap>{Arc::new(AppBootstrap::start(&dir.join("data"),&dir.join("cache")).unwrap())}
#[test]
fn cosmetic_summary_keeps_completion(){let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let lib=LibraryService::new(b.clone());let learn=LearningService::new(b.clone());let detail=lib.get_topic_detail(None,&t).unwrap();
 for les in detail.entities.iter().filter(|e|e.kind=="lesson"){let slides=detail.entities.iter().filter(|e|e.kind=="slide"&&e.parent_id.as_deref()==Some(&les.id)).map(|e|SeenSlideRevision{slide_id:e.id.clone(),revision_id:e.current_revision_id.clone().unwrap()}).collect::<Vec<_>>();learn.complete_lesson_checked(&format!("read-{}",les.id),None,&les.id,les.current_revision_id.as_deref().unwrap(),&slides).unwrap();}
 let ch=detail.entities.iter().find(|e|e.kind=="chapter").unwrap();learn.complete_chapter_summary("sum",None,&ch.id).unwrap();let sum=detail.entities.iter().find(|e|e.kind=="summary").unwrap();let tpl:TemplatePayload=serde_json::from_value(sum.payload.clone()).unwrap();let (out,_)=lib.publish_content_revision("cosmetic",None,&sum.id,&sum.title,&tpl).unwrap();assert!(out.completed);assert!(lib.get_topic_detail(None,&t).unwrap().entities.iter().find(|e|e.id==sum.id).unwrap().completed);
 let mut changed=sum.payload.clone();changed["key_points"][0]["text"]=json!("Nội dung tổng kết đã đổi nghĩa hoàn toàn.");
 let tpl:TemplatePayload=serde_json::from_value(changed).unwrap();let(out,_)=lib.publish_content_revision("semantic",None,&sum.id,&sum.title,&tpl).unwrap();assert!(!out.completed);
}
#[test]
fn dismiss_waits_for_all_blocking_issues(){let d=tempdir().unwrap();let b=boot(d.path());let lib=LibraryService::new(b.clone());let learn=LearningService::new(b);let(t,_)=lib.create_topic("t",None,"Topic","",None).unwrap();let tpl=serde_json::from_value(json!({"template_id":"F-T01","question":"A","answer":"B"})).unwrap();let(c,_)=lib.create_practice_entity("c",None,&t.id,None,"Card",&tpl).unwrap();let(a,_)=learn.report_content_issue("a",None,&c.id,"incorrect","",None,None,false).unwrap();let(z,_)=learn.report_content_issue("z",None,&c.id,"bad-answer","",None,None,false).unwrap();let status=||lib.get_topic_detail_with_mode(None,&t.id,true).unwrap().entities.iter().find(|e|e.id==c.id).unwrap().status.clone();lib.resolve_or_dismiss_issue("close-a",None,&a,"dismiss").unwrap();assert_eq!(status(),"suspended");lib.resolve_or_dismiss_issue("close-z",None,&z,"dismiss").unwrap();assert_eq!(status(),"valid");}
#[test]
fn chapter_is_not_a_reportable_content_target(){let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let detail=LibraryService::new(b.clone()).get_topic_detail(None,&t).unwrap();let ch=detail.entities.iter().find(|e|e.kind=="chapter").unwrap();assert!(LearningService::new(b).report_content_issue("bad",None,&ch.id,"incorrect","",None,None,false).is_err());}
#[test]
fn json_package_blob_is_collected(){let d=tempdir().unwrap();let b=boot(d.path());let t=seed(&b,d.path());let p=d.path().join("transfer.json");LibraryService::new(b.clone()).export_knowledge_json(None,&[t],&p).unwrap();import_one(&b,"transfer",&p);let c=b.db.lock_writer().unwrap();let n:i64=c.query_row("SELECT COUNT(*) FROM source_blobs sb WHERE NOT EXISTS(SELECT 1 FROM document_versions dv WHERE dv.blob_sha256=sb.sha256)",[],|r|r.get(0)).unwrap();assert_eq!(n,0);}
#[test]
fn matching_partitions_preserve_every_pair_and_dependency() {
 for (n,mut expected) in [(1,vec![]),(2,vec![2]),(6,vec![6]),(7,vec![5,2]),(8,vec![6,2]),(13,vec![6,5,2])] {
  let d=tempdir().unwrap();let b=boot(d.path());let p=d.path().join("pairs.md");let mut text=String::from("# Chương A\n## Bài A\n");
  for i in 0..n {text.push_str(&format!("Thuật ngữ {i} là định nghĩa riêng số {i} có ý nghĩa quan trọng trong hệ thống.\n\n"));}
  fs::write(&p,text).unwrap();let topic=import_one(&b,"pairs",&p);let detail=LibraryService::new(b).get_topic_detail_with_mode(None,&topic,true).unwrap();
  let games:Vec<_>=detail.entities.iter().filter(|e|e.template_id.as_deref()==Some("G-T01")).collect();
  let mut sizes=games.iter().map(|e|e.payload["pairs"].as_array().unwrap().len()).collect::<Vec<_>>();sizes.sort();expected.sort();assert_eq!(sizes,expected,"n={n}");
  let mut terms=std::collections::HashSet::new();
  for game in games {for pair in game.payload["pairs"].as_array().unwrap() {assert!(terms.insert(pair["left"].as_str().unwrap().to_string()));for ku in pair["dependency_refs"].as_array().unwrap(){assert!(detail.entities.iter().any(|e|Some(e.id.as_str())==ku.as_str()));}}}
  if n>=2 {assert_eq!(terms.len(),n);}
 }
}
#[test]
fn malformed_sha_cannot_reach_filename_slice(){let d=tempdir().unwrap();let b=boot(d.path());for bad in ["abc","ééééé","../../bad"]{assert!(b.blobs.read().unwrap().resolve_blob_path(bad).is_err());}let t=seed(&b,d.path());let lib=LibraryService::new(b);let detail=lib.get_topic_detail(None,&t).unwrap();assert!(lib.prepare_external_source_file(None,&detail.sources[0].id).is_ok());}

#[test]
fn failed_commit_retains_checkpoint_and_cancel_does_not_poison_retry() {
    let d=tempdir().unwrap(); let b=boot(d.path()); let import=ImportService::new(b.clone());
    let p=d.path().join("retry.md");fs::write(&p,"# Chapter\n## Lesson\nThuật toán là một chuỗi hữu hạn các bước có thứ tự để giải quyết vấn đề cụ thể.\n").unwrap();
    let handles=import.register_native_paths(&[p]);
    let (batch,_)=import.start_import("retry-import",None,&StartImportPayload{handle_ids:vec![handles[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();
    let job=&batch.job_ids[0];
    b.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_publish BEFORE INSERT ON entities BEGIN SELECT RAISE(ABORT,'injected publish failure'); END;").unwrap();
    let (failed,_)=import.process_job(job).unwrap();assert_eq!(failed.state,"failed");
    let n:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM import_checkpoints WHERE job_id=?1",[job],|r|r.get(0)).unwrap();assert!(n>=1,"retryable checkpoints were deleted");
    assert_eq!(import.cancel_job(job).unwrap().0.state,"failed");
    b.db.lock_writer().unwrap().execute_batch("DROP TRIGGER fail_publish;").unwrap();
    let (_,_,run)=import.retry_import_job_prepare("retry",None,job,failed.job_version).unwrap();assert!(run);
    assert_eq!(import.process_job(job).unwrap().0.state,"completed");
    let n:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM import_checkpoints WHERE job_id=?1",[job],|r|r.get(0)).unwrap();assert_eq!(n,0);
}

#[test]
fn model_file_guard_serializes_access_and_releases_on_drop() {
    use std::sync::Barrier;
    let d=tempdir().unwrap();let b=boot(d.path());let barrier=Arc::new(Barrier::new(2));
    let worker={let b=b.clone();let barrier=barrier.clone();std::thread::spawn(move||{let _guard=b.try_acquire_model_guard().unwrap();barrier.wait();barrier.wait();})};
    barrier.wait();assert_eq!(b.try_acquire_model_guard().err().unwrap().code,"ACTIVE_JOB_CONFLICT");barrier.wait();worker.join().unwrap();assert!(b.try_acquire_model_guard().is_ok());
}

#[test]
fn shutdown_epoch_prevents_stale_import_reactivation() {
    use knowledge_desktop_lib::infra::ai::runtime::{LocalAiRuntime,AiIntent};
    let rt=LocalAiRuntime::new();let old=rt.intent_epoch();rt.set_intent(AiIntent::Off);
    assert!(!rt.activate_if_unchanged(old));assert_eq!(rt.intent(),AiIntent::Off);
    let epoch=rt.intent_epoch();assert!(rt.activate_if_unchanged(epoch));
    let epoch=rt.intent_epoch();rt.set_intent(AiIntent::PendingOffFinish);assert!(!rt.activate_if_unchanged(epoch));
}

#[test]
fn installed_model_verifier_rejects_symlink_and_wrong_hash() {
    use knowledge_desktop_lib::infra::ai::{manifest::MODEL_CATALOG,downloader::verify_installed_model};
    use sha2::{Sha256,Digest};
    let d=tempdir().unwrap();let mut entry=MODEL_CATALOG[0].clone();let bytes=b"GGUF\x03\x00\x00\x00fixture";
    let sha=hex::encode(Sha256::digest(bytes));entry.sha256=Box::leak(sha.into_boxed_str());entry.expected_bytes=bytes.len() as u64;
    let dir=d.path().join("models").join(entry.id);fs::create_dir_all(&dir).unwrap();let path=dir.join(entry.filename);fs::write(&path,bytes).unwrap();assert!(verify_installed_model(d.path(),&entry).is_ok());
    fs::write(&path,b"GGUF\x03\x00\x00\x00corrupt").unwrap();assert!(verify_installed_model(d.path(),&entry).is_err());
    #[cfg(unix)] {fs::remove_file(&path).unwrap();let external=d.path().join("external.gguf");fs::write(&external,bytes).unwrap();std::os::unix::fs::symlink(&external,&path).unwrap();assert!(verify_installed_model(d.path(),&entry).is_err());}
}

#[test]
fn hiding_a_cancelled_receipt_does_not_release_another_jobs_pin() {
 let d=tempdir().unwrap();let b=boot(d.path());let import=ImportService::new(b.clone());let path=d.path().join("shared.md");fs::write(&path,"Shared import source").unwrap();
 let handles=import.register_native_paths(&[path.clone(),path]);
 let (batch,_)=import.start_import("shared",None,&StartImportPayload{handle_ids:handles.iter().map(|h|h.handle_id.clone()).collect(),target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();
 let sha:String=b.db.lock_writer().unwrap().query_row("SELECT staged_blob_sha256 FROM import_jobs WHERE id=?1",[&batch.job_ids[0]],|r|r.get(0)).unwrap();
 import.cancel_job(&batch.job_ids[0]).unwrap();assert!(b.blobs.read().unwrap().is_pinned(&sha));
 import.hide_terminal_receipt(&batch.job_ids[0]).unwrap();assert!(b.blobs.read().unwrap().is_pinned(&sha));
 assert_eq!(import.process_job(&batch.job_ids[1]).unwrap().0.state,"completed");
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
fn suspended_summary_must_block_chapter_practice() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let t = seed(&b, d.path());
    let ch = complete_chapter(&b, &t);
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let detail = lib.get_topic_detail(None, &t).unwrap();
    let sum = detail
        .entities
        .iter()
        .find(|e| e.kind == "summary")
        .unwrap();
    learn
        .report_content_issue(
            "report-summary",
            None,
            &sum.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    let view = lib.get_topic_detail(None, &t).unwrap();
    let summary = view.entities.iter().find(|e| e.id == sum.id).unwrap();
    assert_eq!(summary.status, "suspended");
    println!("summary completed flag={}", summary.completed);
    let res = learn.start_or_resume_session(
        "start-after-report",
        None,
        "chapter",
        Some(&t),
        Some(&ch),
        "flashcard",
        "chapter_auto",
        None,
        None,
        None,
    );
    assert_eq!(res.unwrap_err().code, "NO_ELIGIBLE_CONTENT");
}
#[test]
fn cosmetic_save_must_not_unlock_card_with_open_blocking_issue() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let (t, _) = lib.create_topic("t", None, "Topic", "", None).unwrap();
    let tpl =
        serde_json::from_value(json!({"template_id":"F-T01","question":"A","answer":"B"})).unwrap();
    let (c, _) = lib
        .create_practice_entity("c", None, &t.id, None, "Card", &tpl)
        .unwrap();
    let (issue, _) = learn
        .report_content_issue(
            "report-card",
            None,
            &c.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    lib.publish_content_revision("cosmetic", None, &c.id, "Renamed Card", &tpl)
        .unwrap();
    let v = lib.get_topic_detail_with_mode(None, &t.id, true).unwrap();
    let card = v.entities.iter().find(|e| e.id == c.id).unwrap();
    let issue = v.issues.iter().find(|e| e.id == issue).unwrap();
    println!(
        "card status={} while blocking issue state={}",
        card.status, issue.state
    );
    assert_eq!(
        card.status, "suspended",
        "Open blocking issue must still suspend published content"
    );
}

#[test]
fn resolving_legacy_summary_report_on_chapter_restores_chapter() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let t = seed(&b, d.path());
    let lib = LibraryService::new(b.clone());
    let view = lib.get_topic_detail(None, &t).unwrap();
    let chapter = view.entities.iter().find(|e| e.kind == "chapter").unwrap();
    // Persist the exact structural target accepted by the pre-fix POP-26 backend.
    {
        let c = b.db.lock_writer().unwrap();
        c.execute("INSERT INTO review_issues (id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,state,created_at,updated_at) SELECT 'legacy-summary',topic_id,id,current_revision_id,'lesson','incorrect','Legacy summary report','','open',0,0 FROM entities WHERE id=?1",[&chapter.id]).unwrap();
        c.execute(
            "UPDATE entities SET status='suspended' WHERE id=?1",
            [&chapter.id],
        )
        .unwrap();
    }
    lib.resolve_or_dismiss_issue("resolve-legacy", None, "legacy-summary", "resolve")
        .unwrap();
    let v = lib.get_topic_detail_with_mode(None, &t, true).unwrap();
    let ch = v.entities.iter().find(|e| e.id == chapter.id).unwrap();
    let issue = v.issues.iter().find(|e| e.id == "legacy-summary");
    println!(
        "LEGACY: chapter status={}, issue projection present={}",
        ch.status,
        issue.is_some()
    );
    assert_eq!(
        ch.status, "valid",
        "Resolved legacy chapter-target report must not leave the chapter suspended"
    );
}

fn db_snapshot(b: &AppBootstrap) -> Vec<(String, Vec<Vec<String>>)> {
    let c = b.db.lock_writer().unwrap();
    [
        "db_meta",
        "entities",
        "content_revisions",
        "content_dependencies",
        "content_drafts",
        "review_issues",
        "lesson_progress",
        "chapter_progress",
        "flashcard_schedules",
        "review_events",
        "practice_credits",
        "practice_attempts",
        "learning_sessions",
        "session_items",
        "operation_log",
        "event_outbox",
    ]
    .iter()
    .map(|table| {
        let mut st = c
            .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
            .unwrap();
        let columns = st.column_count();
        let rows = st
            .query_map([], |row| {
                Ok((0..columns)
                    .map(|i| format!("{:?}", row.get_ref(i).unwrap()))
                    .collect::<Vec<_>>())
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        (table.to_string(), rows)
    })
    .collect()
}

fn legacy_issue(b: &AppBootstrap, chapter: &str, issue: &str) {
    let c = b.db.lock_writer().unwrap();
    c.execute("INSERT INTO review_issues (id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,state,created_at,updated_at)
       SELECT ?2,topic_id,id,current_revision_id,'lesson','incorrect','Legacy summary report','','open',0,0 FROM entities WHERE id=?1",
       rusqlite::params![chapter,issue]).unwrap();
    c.execute(
        "UPDATE entities SET status='suspended' WHERE id=?1",
        [chapter],
    )
    .unwrap();
}

#[test]
fn summary_gate_rechecks_active_actions_and_paused_resume_without_losing_progress() {
    for mode in ["flashcard", "qa", "game"] {
        let d = tempdir().unwrap();
        let b = boot(d.path());
        let t = seed(&b, d.path());
        let ch = complete_chapter(&b, &t);
        let lib = LibraryService::new(b.clone());
        let learn = LearningService::new(b.clone());
        let detail = lib.get_topic_detail(None, &t).unwrap();
        let lesson = &detail
            .entities
            .iter()
            .find(|e| e.kind == "lesson")
            .unwrap()
            .id;
        let summary = &detail
            .entities
            .iter()
            .find(|e| e.kind == "summary")
            .unwrap()
            .id;
        let question:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T03","question":"Explain","reference_answer":"Reference","criteria":["Correct"]})).unwrap();
        let (question, _) = lib
            .create_practice_entity(
                "extra-question",
                None,
                &t,
                Some(lesson),
                "Explain",
                &question,
            )
            .unwrap();
        let game:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T02","ordered_steps":[{"id":"a","text":"First"},{"id":"b","text":"Second"}]})).unwrap();
        lib.create_practice_entity("extra-game", None, &t, Some(lesson), "Order", &game)
            .unwrap();
        let game_type = (mode == "game").then_some("G-T02");
        let (session, _) = learn
            .start_or_resume_session(
                "active",
                None,
                "chapter",
                Some(&t),
                Some(&ch),
                mode,
                "practice",
                game_type,
                None,
                None,
            )
            .unwrap();
        let item = if mode == "qa" {
            session
                .items
                .iter()
                .find(|i| i.entity_id == question.id)
                .unwrap()
        } else {
            &session.items[0]
        };
        if mode == "flashcard" {
            learn
                .reveal_flashcard("before-lock", None, &session.id, &item.id)
                .unwrap();
        }
        if mode == "qa" {
            learn
                .submit_qa_answer(
                    "before-lock",
                    None,
                    &session.id,
                    &item.id,
                    &json!({"text":"My answer"}),
                )
                .unwrap();
        }
        let (issue, _) = learn
            .report_content_issue(
                "block-summary",
                None,
                summary,
                "incorrect",
                "",
                None,
                None,
                false,
            )
            .unwrap();
        let before = db_snapshot(&b);
        if mode == "flashcard" {
            assert_eq!(
                learn
                    .grade_flashcard("blocked-grade", None, &session.id, &item.id, 3)
                    .unwrap_err()
                    .code,
                "INVALID_STATE"
            );
            assert_eq!(
                learn
                    .reveal_flashcard("blocked-reveal", None, &session.id, &session.items[1].id)
                    .unwrap_err()
                    .code,
                "INVALID_STATE"
            );
        } else if mode == "qa" {
            assert_eq!(
                learn
                    .submit_self_assessment(
                        "blocked-self",
                        None,
                        &session.id,
                        &item.id,
                        "self_correct"
                    )
                    .unwrap_err()
                    .code,
                "INVALID_STATE"
            );
            let other = session.items.iter().find(|i| i.id != item.id).unwrap();
            assert_eq!(
                learn
                    .submit_qa_answer("blocked-qa", None, &session.id, &other.id, &json!({}))
                    .unwrap_err()
                    .code,
                "INVALID_STATE"
            );
        } else {
            assert_eq!(
                learn
                    .submit_game_action(
                        "blocked-game",
                        None,
                        &session.id,
                        &item.id,
                        &json!({"step_ids":["a","b"]})
                    )
                    .unwrap_err()
                    .code,
                "INVALID_STATE"
            );
        }
        assert_eq!(before, db_snapshot(&b), "denied {mode} action mutated data");
        let (paused, _) = learn
            .finish_or_pause_session("pause", None, &session.id, false, 0)
            .unwrap();
        let before = db_snapshot(&b);
        assert_eq!(
            learn
                .start_or_resume_session(
                    "blocked-resume",
                    None,
                    "chapter",
                    Some(&t),
                    Some(&ch),
                    mode,
                    "practice",
                    game_type,
                    None,
                    Some(&session.id)
                )
                .unwrap_err()
                .code,
            "NO_ELIGIBLE_CONTENT"
        );
        assert_eq!(
            before,
            db_snapshot(&b),
            "denied resume changed the paused queue"
        );
        lib.resolve_or_dismiss_issue("unblock", None, &issue, "dismiss")
            .unwrap();
        let (resumed, _) = learn
            .start_or_resume_session(
                "resume",
                None,
                "chapter",
                Some(&t),
                Some(&ch),
                mode,
                "practice",
                game_type,
                None,
                Some(&session.id),
            )
            .unwrap();
        assert_eq!(resumed.id, session.id);
        assert_eq!(resumed.items.len(), paused.items.len());
        for (a, b) in resumed.items.iter().zip(&paused.items) {
            assert_eq!((&a.id, &a.phase), (&b.id, &b.phase));
        }
        if mode == "flashcard" {
            learn
                .grade_flashcard("after-unlock", None, &resumed.id, &item.id, 3)
                .unwrap();
        }
        if mode == "qa" {
            learn
                .submit_self_assessment("after-unlock", None, &resumed.id, &item.id, "self_correct")
                .unwrap();
        }
        if mode == "game" {
            learn
                .submit_game_action(
                    "after-unlock",
                    None,
                    &resumed.id,
                    &item.id,
                    &json!({"step_ids":["a","b"]}),
                )
                .unwrap();
        }
    }
}

#[test]
fn mixed_global_queue_resumes_eligible_items_and_retains_temporarily_blocked_items() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let mut topics = Vec::new();
    for n in 0..2 {
        let p = d.path().join(format!("topic-{n}.md"));
        fs::write(&p,format!("# Chapter {n}\n## Lesson {n}\nTerm {n} là định nghĩa rõ ràng cho khái niệm trong chủ đề số {n}.\n")).unwrap();
        let t = import_one(&b, &format!("import-{n}"), &p);
        complete_chapter(&b, &t);
        topics.push(t);
    }
    let (session, _) = learn
        .start_or_resume_session(
            "global",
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
    assert!(session.items.len() >= 2);
    let blocked_topic: String =
        b.db.lock_writer()
            .unwrap()
            .query_row(
                "SELECT topic_id FROM entities WHERE id=?1",
                [&session.items[0].entity_id],
                |r| r.get(0),
            )
            .unwrap();
    let detail = lib.get_topic_detail(None, &blocked_topic).unwrap();
    let summary = &detail
        .entities
        .iter()
        .find(|e| e.kind == "summary")
        .unwrap()
        .id;
    let (issue, _) = learn
        .report_content_issue("block", None, summary, "incorrect", "", None, None, false)
        .unwrap();
    learn
        .finish_or_pause_session("pause", None, &session.id, false, 0)
        .unwrap();
    let (resumed, _) = learn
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
            Some(&session.id),
        )
        .unwrap();
    assert_eq!(resumed.id, session.id);
    assert_eq!(
        resumed.items.iter().map(|i| &i.id).collect::<Vec<_>>(),
        session.items.iter().map(|i| &i.id).collect::<Vec<_>>()
    );
    let selected = &resumed.items[resumed.cursor_index as usize];
    let selected_topic: String =
        b.db.lock_writer()
            .unwrap()
            .query_row(
                "SELECT topic_id FROM entities WHERE id=?1",
                [&selected.entity_id],
                |r| r.get(0),
            )
            .unwrap();
    assert_ne!(selected_topic, blocked_topic);
    learn
        .reveal_flashcard("reveal-valid", None, &session.id, &selected.id)
        .unwrap();
    learn
        .grade_flashcard("grade-valid", None, &session.id, &selected.id, 3)
        .unwrap();
    lib.resolve_or_dismiss_issue("restore", None, &issue, "resolve")
        .unwrap();
    let (again, _) = learn
        .start_or_resume_session(
            "resume-all",
            None,
            "global",
            None,
            None,
            "flashcard",
            "new",
            None,
            None,
            Some(&session.id),
        )
        .unwrap();
    assert!(again
        .items
        .iter()
        .any(|i| i.id == session.items[0].id && i.phase == "front"));
}

#[test]
fn publish_keeps_issue_suspension_in_dto_projection_and_preserves_cosmetic_schedule() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let (t, _) = lib.create_topic("t", None, "Manual", "", None).unwrap();
    let tpl: TemplatePayload =
        serde_json::from_value(json!({"template_id":"F-T01","question":"A","answer":"B"})).unwrap();
    let (card, _) = lib
        .create_practice_entity("card", None, &t.id, None, "Card", &tpl)
        .unwrap();
    let (s, _) = learn
        .start_or_resume_session(
            "study",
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
        .unwrap();
    learn
        .reveal_flashcard("reveal", None, &s.id, &s.items[0].id)
        .unwrap();
    learn
        .grade_flashcard("grade", None, &s.id, &s.items[0].id, 3)
        .unwrap();
    let schedule: String=b.db.lock_writer().unwrap().query_row("SELECT json_object('revision',recall_revision_id,'version',schedule_version,'due',due_at,'reps',reps) FROM flashcard_schedules WHERE card_id=?1",[&card.id],|r|r.get(0)).unwrap();
    let (issue, _) = learn
        .report_content_issue("issue", None, &card.id, "incorrect", "", None, None, false)
        .unwrap();
    let (out, _) = lib
        .publish_content_revision("cosmetic", None, &card.id, "Renamed", &tpl)
        .unwrap();
    assert_eq!(out.status, "suspended");
    assert_eq!(
        lib.get_topic_detail(None, &t.id)
            .unwrap()
            .entities
            .iter()
            .find(|e| e.id == card.id)
            .unwrap()
            .status,
        out.status
    );
    let after: String=b.db.lock_writer().unwrap().query_row("SELECT json_object('revision',recall_revision_id,'version',schedule_version,'due',due_at,'reps',reps) FROM flashcard_schedules WHERE card_id=?1",[&card.id],|r|r.get(0)).unwrap();
    assert_eq!(schedule, after);
    let changed: TemplatePayload = serde_json::from_value(
        json!({"template_id":"F-T01","question":"A","answer":"Changed meaning"}),
    )
    .unwrap();
    assert_eq!(
        lib.publish_content_revision("semantic", None, &card.id, "Renamed", &changed)
            .unwrap()
            .0
            .status,
        "suspended"
    );
    assert_eq!(
        b.db.lock_writer()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM review_events", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    lib.resolve_or_dismiss_issue("close", None, &issue, "dismiss")
        .unwrap();
    assert_eq!(
        lib.get_topic_detail(None, &t.id)
            .unwrap()
            .entities
            .iter()
            .find(|e| e.id == card.id)
            .unwrap()
            .status,
        "valid"
    );
}

#[test]
fn legacy_chapter_requires_last_issue_and_does_not_restore_other_restrictions() {
    for action in ["resolve", "dismiss"] {
        let d = tempdir().unwrap();
        let b = boot(d.path());
        let t = seed(&b, d.path());
        let lib = LibraryService::new(b.clone());
        let detail = lib.get_topic_detail(None, &t).unwrap();
        let ch = &detail
            .entities
            .iter()
            .find(|e| e.kind == "chapter")
            .unwrap()
            .id;
        legacy_issue(&b, ch, "a");
        legacy_issue(&b, ch, "b");
        lib.resolve_or_dismiss_issue("first", None, "a", action)
            .unwrap();
        let status = || {
            b.db.lock_writer()
                .unwrap()
                .query_row("SELECT status FROM entities WHERE id=?1", [ch], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap()
        };
        assert_eq!(status(), "suspended");
        lib.resolve_or_dismiss_issue("last", None, "b", action)
            .unwrap();
        assert_eq!(status(), "valid");
        let before = db_snapshot(&b);
        assert!(lib
            .resolve_or_dismiss_issue("last", None, "b", action)
            .unwrap()
            .1
            .is_empty());
        assert_eq!(before, db_snapshot(&b));
        legacy_issue(&b, ch, "restricted");
        b.db.lock_writer()
            .unwrap()
            .execute("UPDATE entities SET status='quarantined' WHERE id=?1", [ch])
            .unwrap();
        lib.resolve_or_dismiss_issue("restricted", None, "restricted", action)
            .unwrap();
        assert_eq!(status(), "quarantined");
        legacy_issue(&b, ch, "deleted");
        b.db.lock_writer()
            .unwrap()
            .execute("UPDATE entities SET deleted_at=1 WHERE id=?1", [ch])
            .unwrap();
        lib.resolve_or_dismiss_issue("deleted", None, "deleted", action)
            .unwrap();
        assert_eq!(status(), "suspended");
    }
}

#[test]
fn publish_and_issue_resolution_roll_back_atomically_on_entity_update_failure() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let (t, _) = lib.create_topic("t", None, "Manual", "", None).unwrap();
    let tpl: TemplatePayload =
        serde_json::from_value(json!({"template_id":"F-T01","question":"A","answer":"B"})).unwrap();
    let (card, _) = lib
        .create_practice_entity("card", None, &t.id, None, "Card", &tpl)
        .unwrap();
    let (issue, _) = learn
        .report_content_issue("issue", None, &card.id, "incorrect", "", None, None, false)
        .unwrap();
    b.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_status BEFORE UPDATE ON entities BEGIN SELECT RAISE(ABORT,'injected status failure'); END;").unwrap();
    let before = db_snapshot(&b);
    assert!(lib
        .publish_content_revision("failed-publish", None, &card.id, "New title", &tpl)
        .is_err());
    assert_eq!(before, db_snapshot(&b));
    assert!(lib
        .resolve_or_dismiss_issue("failed-resolve", None, &issue, "dismiss")
        .is_err());
    assert_eq!(before, db_snapshot(&b));
    b.db.lock_writer()
        .unwrap()
        .execute_batch("DROP TRIGGER fail_status;")
        .unwrap();
    let gen = b.db.current_meta().unwrap().generation_id;
    assert_eq!(
        lib.publish_content_revision(
            "stale",
            Some("retired-generation"),
            &card.id,
            "New title",
            &tpl
        )
        .unwrap_err()
        .code,
        "DATABASE_GENERATION_CHANGED"
    );
    assert_eq!(before, db_snapshot(&b));
    let (out, _) = lib
        .publish_content_revision("publish", Some(&gen), &card.id, "New title", &tpl)
        .unwrap();
    assert_eq!(out.status, "suspended");
    let committed = db_snapshot(&b);
    let (replay, events) = lib
        .publish_content_revision("publish", Some(&gen), &card.id, "New title", &tpl)
        .unwrap();
    assert_eq!(out.current_revision_id, replay.current_revision_id);
    assert!(events.is_empty());
    assert_eq!(committed, db_snapshot(&b));
}

#[test]
fn concurrent_report_and_publish_cannot_leave_open_issue_on_valid_card() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let (t, _) = lib.create_topic("t", None, "Manual", "", None).unwrap();
    let tpl: TemplatePayload =
        serde_json::from_value(json!({"template_id":"F-T01","question":"A","answer":"B"})).unwrap();
    let (card, _) = lib
        .create_practice_entity("card", None, &t.id, None, "Card", &tpl)
        .unwrap();
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let report = {
        let b = b.clone();
        let id = card.id.clone();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            LearningService::new(b)
                .report_content_issue("race-report", None, &id, "incorrect", "", None, None, false)
                .unwrap();
        })
    };
    let publish = {
        let b = b.clone();
        let id = card.id.clone();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            LibraryService::new(b)
                .publish_content_revision("race-publish", None, &id, "Changed title", &tpl)
                .unwrap();
        })
    };
    barrier.wait();
    report.join().unwrap();
    publish.join().unwrap();
    let v = lib.get_topic_detail(None, &t.id).unwrap();
    assert_eq!(
        v.entities.iter().find(|e| e.id == card.id).unwrap().status,
        "suspended"
    );
    assert_eq!(v.open_issue_count, 1);
}

#[test]
fn proposal_cannot_unlock_another_issue_and_dependency_suspension_is_retained() {
    let d = tempdir().unwrap();
    let b = boot(d.path());
    let lib = LibraryService::new(b.clone());
    let learn = LearningService::new(b.clone());
    let (t, _) = lib.create_topic("t", None, "Manual", "", None).unwrap();
    let tpl: TemplatePayload =
        serde_json::from_value(json!({"template_id":"F-T01","question":"A","answer":"B"})).unwrap();
    let (card, _) = lib
        .create_practice_entity("card", None, &t.id, None, "Card", &tpl)
        .unwrap();
    let (issue, _) = learn
        .report_content_issue("issue", None, &card.id, "incorrect", "", None, None, false)
        .unwrap();
    let proposed = json!({"template_id":"F-T01","question":"A","answer":"Corrected"}).to_string();
    b.db.lock_writer().unwrap().execute("INSERT INTO review_issues (id,topic_id,target_entity_id,target_revision_id,kind,reason_code,title,detail,state,proposed_payload_json,created_at,updated_at) SELECT 'proposal',topic_id,id,current_revision_id,'proposal','conflict','Update','','open',?2,0,0 FROM entities WHERE id=?1",rusqlite::params![&card.id,proposed]).unwrap();
    lib.resolve_or_dismiss_issue("apply", None, "proposal", "apply")
        .unwrap();
    assert_eq!(
        lib.get_topic_detail(None, &t.id)
            .unwrap()
            .entities
            .iter()
            .find(|e| e.id == card.id)
            .unwrap()
            .status,
        "suspended"
    );
    lib.resolve_or_dismiss_issue("dismiss", None, &issue, "dismiss")
        .unwrap();
    assert_eq!(
        lib.get_topic_detail(None, &t.id)
            .unwrap()
            .entities
            .iter()
            .find(|e| e.id == card.id)
            .unwrap()
            .status,
        "valid"
    );
    let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T01","question":"Q","options":[{"id":"a","text":"A"},{"id":"b","text":"B"}],"correct_id":"a"})).unwrap();
    let (q, _) = lib
        .create_practice_entity("q", None, &t.id, None, "Question", &q)
        .unwrap();
    let g: TemplatePayload =
        serde_json::from_value(json!({"template_id":"G-T03","question_ref":q.id})).unwrap();
    let (g, _) = lib
        .create_practice_entity("g", None, &t.id, None, "Game", &g)
        .unwrap();
    let (gi, _) = learn
        .report_content_issue(
            "game-issue",
            None,
            &g.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    let (qi, _) = learn
        .report_content_issue(
            "question-issue",
            None,
            &q.id,
            "incorrect",
            "",
            None,
            None,
            false,
        )
        .unwrap();
    lib.resolve_or_dismiss_issue("dismiss-game", None, &gi, "dismiss")
        .unwrap();
    assert_eq!(
        lib.get_topic_detail(None, &t.id)
            .unwrap()
            .entities
            .iter()
            .find(|e| e.id == g.id)
            .unwrap()
            .status,
        "suspended"
    );
    lib.resolve_or_dismiss_issue("dismiss-question", None, &qi, "dismiss")
        .unwrap();
    lib.resolve_or_dismiss_issue("retry-dismiss-game", None, &gi, "dismiss")
        .unwrap();
    assert_eq!(
        lib.get_topic_detail(None, &t.id)
            .unwrap()
            .entities
            .iter()
            .find(|e| e.id == g.id)
            .unwrap()
            .status,
        "valid"
    );
}
