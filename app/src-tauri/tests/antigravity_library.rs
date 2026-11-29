use knowledge_desktop_lib::{app_services::{bootstrap::AppBootstrap,library_service::LibraryService,learning_service::LearningService},domain::types::TemplatePayload};
use serde_json::json;
use std::sync::Arc;
fn pair()->(tempfile::TempDir,Arc<AppBootstrap>,LibraryService,LearningService,String,String,String){
 let d=tempfile::tempdir().unwrap();let b=Arc::new(AppBootstrap::start(&d.path().join("data"),&d.path().join("cache")).unwrap());let lib=LibraryService::new(b.clone());let l=LearningService::new(b.clone());let(t,_)=lib.create_topic("t",None,"Linked","",None).unwrap();
 let q:TemplatePayload=serde_json::from_value(json!({"template_id":"Q-T01","question":"Which?","options":[{"id":"a","text":"A"},{"id":"b","text":"B"}],"correct_id":"a"})).unwrap();let(q,_)=lib.create_practice_entity("q",None,&t.id,None,"Question",&q).unwrap();
 let g:TemplatePayload=serde_json::from_value(json!({"template_id":"G-T03","question_ref":q.id})).unwrap();let(g,_)=lib.create_practice_entity("g",None,&t.id,None,"Game",&g).unwrap();(d,b,lib,l,t.id,q.id,g.id)
}
#[test]
fn reg_b08_child_resolved_before_parent_recovers_without_touching_history(){
 let(_d,b,lib,l,t,q,g)=pair();let(qi,_)=l.report_content_issue("qr",None,&q,"answer_wrong","",None,None,false).unwrap();let(gi,_)=l.report_content_issue("gr",None,&g,"answer_wrong","",None,None,false).unwrap();
 lib.resolve_or_dismiss_issue("child",None,&gi,"resolve").unwrap();lib.resolve_or_dismiss_issue("parent",None,&qi,"resolve").unwrap();
 let detail=lib.get_topic_detail(None,&t).unwrap();assert_eq!(detail.entities.iter().find(|e|e.id==g).unwrap().status,"valid");
 assert_eq!(b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM content_revisions",[],|r|r.get::<_,i64>(0)).unwrap(),2);
}
#[test]
fn reg_b08_other_open_blocker_must_keep_child_suspended(){
 let(_d,_b,lib,l,t,q,g)=pair();let(qi,_)=l.report_content_issue("qr",None,&q,"answer_wrong","",None,None,false).unwrap();l.report_content_issue("gr",None,&g,"answer_wrong","",None,None,false).unwrap();lib.resolve_or_dismiss_issue("parent",None,&qi,"resolve").unwrap();
 assert_eq!(lib.get_topic_detail(None,&t).unwrap().entities.iter().find(|e|e.id==g).unwrap().status,"suspended");
}
#[test]
fn reg_b08_resolution_and_recovery_roll_back_together(){
 let(_d,b,lib,l,t,q,g)=pair();let(qi,_)=l.report_content_issue("qr",None,&q,"answer_wrong","",None,None,false).unwrap();let(gi,_)=l.report_content_issue("gr",None,&g,"answer_wrong","",None,None,false).unwrap();lib.resolve_or_dismiss_issue("child",None,&gi,"resolve").unwrap();
 b.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER fail_recover BEFORE UPDATE OF status ON entities WHEN NEW.id != OLD.id OR (NEW.id IS NOT NULL AND OLD.status='suspended' AND NEW.status='valid' AND OLD.template_id='G-T03') BEGIN SELECT RAISE(ABORT,'injected recovery failure'); END;").unwrap();
 assert!(lib.resolve_or_dismiss_issue("parent",None,&qi,"resolve").is_err());
 let detail=lib.get_topic_detail(None,&t).unwrap();assert_eq!(detail.entities.iter().find(|e|e.id==q).unwrap().status,"suspended");assert_eq!(detail.issues.iter().find(|i|i.id==qi).unwrap().state,"open");
}
#[test]
fn reg_b08_controlled_legacy_manifest_revalidates_and_replays(){
 let(_d,b,lib,l,t,q,g)=pair();let(qi,_)=l.report_content_issue("qr",None,&q,"answer_wrong","",None,None,false).unwrap();let(gi,_)=l.report_content_issue("gr",None,&g,"answer_wrong","",None,None,false).unwrap();lib.resolve_or_dismiss_issue("child",None,&gi,"resolve").unwrap();lib.resolve_or_dismiss_issue("parent",None,&qi,"resolve").unwrap();
 b.db.lock_writer().unwrap().execute("UPDATE entities SET status='suspended' WHERE id=?1",[&g]).unwrap();
 let manifest=lib.plan_issue_suspension_recovery(&t).unwrap();assert_eq!(manifest.entity_ids,vec![g.clone()]);
 let(recovered,_)=lib.apply_issue_suspension_recovery("legacy-recovery",&manifest).unwrap();assert_eq!(recovered,vec![g.clone()]);let(replay,events)=lib.apply_issue_suspension_recovery("legacy-recovery",&manifest).unwrap();assert_eq!(replay,recovered);assert!(events.is_empty());assert!(lib.plan_issue_suspension_recovery(&t).unwrap().entity_ids.is_empty());
}
#[test]
fn reg_b08_stale_legacy_manifest_cannot_restore_a_newly_blocked_item(){
 let(_d,b,lib,l,t,q,g)=pair();let(qi,_)=l.report_content_issue("qr",None,&q,"answer_wrong","",None,None,false).unwrap();let(gi,_)=l.report_content_issue("gr",None,&g,"answer_wrong","",None,None,false).unwrap();lib.resolve_or_dismiss_issue("child",None,&gi,"resolve").unwrap();lib.resolve_or_dismiss_issue("parent",None,&qi,"resolve").unwrap();b.db.lock_writer().unwrap().execute("UPDATE entities SET status='suspended' WHERE id=?1",[&g]).unwrap();let manifest=lib.plan_issue_suspension_recovery(&t).unwrap();l.report_content_issue("new-block",None,&g,"answer_wrong","",None,None,false).unwrap();
 assert_eq!(lib.apply_issue_suspension_recovery("stale-repair",&manifest).unwrap_err().code,"REVISION_CONFLICT");assert_eq!(lib.get_topic_detail(None,&t).unwrap().entities.iter().find(|e|e.id==g).unwrap().status,"suspended");
}
#[test]
fn reg_p14_export_does_not_follow_or_replace_a_predictable_temp_symlink(){
 let(d,_b,lib,_l,t,_,_)=pair();let victim=d.path().join("external");std::fs::write(&victim,b"keep").unwrap();let dest=d.path().join("export.json");let old_temp=dest.with_extension("json.tmp");std::os::unix::fs::symlink(&victim,&old_temp).unwrap();
 lib.export_knowledge_json(None,&[t],&dest).unwrap();assert_eq!(std::fs::read(&victim).unwrap(),b"keep");assert!(old_temp.is_symlink());assert!(dest.is_file());
}
#[test]
fn reg_p10_shortcut_arrow_aliases_have_one_canonical_key(){
 use knowledge_desktop_lib::domain::settings_policy::canonicalize_shortcut;
 assert_eq!(canonicalize_shortcut("⌘ ArrowLeft"),canonicalize_shortcut("⌘ ←"));
 assert_eq!(canonicalize_shortcut("ArrowDown"),canonicalize_shortcut("↓"));
}

#[test]
fn reg_b11_stale_editor_does_not_write_a_draft_or_publish() {
    let (_dir, boot, lib, _learning, _topic, question, _game) = pair();
    let payload = serde_json::from_value::<TemplatePayload>(json!({
        "template_id":"Q-T01", "question":"Which?", "options":[{"id":"a","text":"A"},{"id":"b","text":"B"}], "correct_id":"a"
    })).unwrap();
    let revision = boot.db.current_meta().unwrap().data_revision;
    assert_eq!(lib.save_content_draft_checked("stale-draft", None, &question, &payload, Some("obsolete")).unwrap_err().code, "REVISION_CONFLICT");
    assert_eq!(lib.publish_content_revision_checked("stale-publish", None, &question, "Wrong target revision", &payload, Some("obsolete")).unwrap_err().code, "REVISION_CONFLICT");
    assert_eq!(boot.db.current_meta().unwrap().data_revision, revision);
    assert!(lib.load_content_draft(None, &question).unwrap().is_none());
}
