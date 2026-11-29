use super::*;
use crate::app_services::library_service::LibraryService;
use std::cell::RefCell;

thread_local! { static AFTER_METADATA: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::new(None); }
pub(super) fn after_metadata() {
    if let Some(hook) = AFTER_METADATA.with(|slot|slot.take()) { hook(); }
}

#[test]
fn delete_and_gc_after_metadata_cannot_publish_reprocess_proposals() {
    let dir=tempfile::tempdir().unwrap();let boot=Arc::new(AppBootstrap::start(&dir.path().join("data"),&dir.path().join("cache")).unwrap());
    let source=dir.path().join("source.md");std::fs::write(&source,"# Chapter\n## Lesson\nA real source paragraph for a lesson.").unwrap();
    let service=ImportService::new(boot.clone());let handles=service.register_native_paths(&[source]);
    let (batch,_)=service.start_import("start",None,&StartImportPayload{handle_ids:vec![handles[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();
    let done=service.process_job(&batch.job_ids[0]).unwrap().0;let topic=done.published_topic_ids[0].clone();
    let other=topic.clone();let lib=LibraryService::new(boot.clone());
    AFTER_METADATA.with(|slot|slot.replace(Some(Box::new(move||{
        let impact=lib.get_delete_topics_impact(None,std::slice::from_ref(&other)).unwrap();
        lib.delete_topics("delete",None,&[other],Some(&impact.token)).unwrap();
    }))));
    let gen=boot.db.current_meta().unwrap().generation_id;
    let err=service.reprocess_document_with_password("reprocess",Some(&gen),&topic,None,None).unwrap_err();
    let proposals:i64=boot.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM review_issues WHERE reason_code='reprocess_proposal'",[],|r|r.get(0)).unwrap();
    println!("metadata -> delete topic and GC -> pin: {} proposals={proposals}",err.code);
    assert_eq!(err.code,"SOURCE_NOT_FOUND");assert_eq!(proposals,0);
}
