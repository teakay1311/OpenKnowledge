use knowledge_desktop_lib::app_services::{bootstrap::AppBootstrap, import_service::{ImportService,StartImportPayload}, settings_service::SettingsService};
use knowledge_desktop_lib::infra::{ai::runtime::LocalAiRuntime, extractors::markdown::extract_markdown_str};
use std::{fs,path::Path,sync::Arc};
use tempfile::tempdir;
fn boot(p:&Path)->Arc<AppBootstrap>{Arc::new(AppBootstrap::start(&p.join("data"),&p.join("cache")).unwrap())}
fn table(width:usize,rows:usize)->String{format!("|{}\n|{}\n{}", "h|".repeat(width),"-|".repeat(width),"|x|\n".repeat(rows))}
#[test]
fn markdown_limits_materialized_cells_before_expansion(){
 for raw in [table(1025,1),table(200,400),format!("{}\n{}",table(512,99), table(512,49))]{
 let doc=extract_markdown_str(&format!("# Before\n\n{raw}\n# After\n"),"source.md").unwrap();
 assert!(doc.blocks.iter().any(|b|b.unresolved_reason.is_some()&&raw.contains(&b.raw_text)&&!b.raw_text.is_empty()));
 assert!(doc.blocks.iter().any(|b|b.raw_text=="After")); assert!(!doc.warnings.is_empty());
 assert!(doc.blocks.iter().map(|b|b.table_columns.len()+b.table_rows.iter().map(Vec::len).sum::<usize>()).sum::<usize>()<=65536);
 }
 let raw=table(1024,63);let doc=extract_markdown_str(&raw,"ok.md").unwrap();assert!(doc.warnings.is_empty());assert_eq!(doc.blocks[0].table_rows.len(),63);
}
#[test]
fn clear_quarantine_protects_active_transfers_and_symlinks(){
 let d=tempdir().unwrap();let b=boot(d.path());let s=SettingsService::new(b.clone(),Arc::new(LocalAiRuntime::new()));let q=b.data_dir.join("downloads/quarantine");fs::create_dir_all(&q).unwrap();let file=q.join("bad.gguf.quarantined");fs::write(&file,b"badbytes").unwrap();let preserved=d.path().join("external");fs::write(&preserved,b"keep").unwrap();std::os::unix::fs::symlink(&preserved,q.join("link")).unwrap();let hold=b.try_acquire_model_guard().unwrap();s.clear_cache().unwrap();assert!(file.exists());drop(hold);let result=s.clear_cache().unwrap();assert_eq!(result.removed_bytes_logical,8);assert!(!file.exists());assert_eq!(fs::read(preserved).unwrap(),b"keep");
}
#[test]
fn ag_bug26_idempotent_retry_replays_worker_start_after_cancel() {
 let d=tempdir().unwrap();let b=boot(d.path());let import=ImportService::new(b.clone());let file=d.path().join("retry.md");fs::write(&file,"# C\n## L\nThuật toán là chuỗi các bước thực hiện có thứ tự để giải quyết bài toán.\n").unwrap();
 let h=import.register_native_paths(&[file]);let(batch,_)=import.start_import("ag26-start",None,&StartImportPayload{handle_ids:vec![h[0].handle_id.clone()],target_mode:"separate".into(),target_folder_id:None,target_topic_id:None,group_title:None}).unwrap();let id=&batch.job_ids[0];
 b.db.lock_writer().unwrap().execute_batch("CREATE TRIGGER ag_fail BEFORE INSERT ON entities BEGIN SELECT RAISE(ABORT,'injected failure');END;").unwrap();let(failed,_)=import.process_job(id).unwrap();assert_eq!(failed.state,"failed");b.db.lock_writer().unwrap().execute_batch("DROP TRIGGER ag_fail;").unwrap();
 let(_,events,run)=import.retry_import_job_prepare("ag26-retry",None,id,failed.job_version).unwrap();assert!(run);assert!(!events.is_empty());import.cancel_job(id).unwrap();
 let(view,events,run)=import.retry_import_job_prepare("ag26-retry",None,id,failed.job_version).unwrap();let actual=import.get_task_snapshot(None).unwrap().into_iter().find(|j|&j.id==id).unwrap();println!("BUG-26 replay_state={} db_state={} events={} should_run={}",view.state,actual.state,events.len(),run);assert!(events.is_empty());assert!(!run);assert_eq!(view.state,"queued");assert_eq!(actual.state,"cancelled");let(after,worker_events)=import.process_job(id).unwrap();let topics:i64=b.db.lock_writer().unwrap().query_row("SELECT COUNT(*) FROM topics",[],|r|r.get(0)).unwrap();println!("BUG-26 worker_after_replay={} events={} published_topics={}",after.state,worker_events.len(),topics);assert_eq!(after.state,"cancelled");assert!(worker_events.is_empty());assert_eq!(topics,0);
}

#[test]
fn verified_model_requires_current_header_and_file_identity() {
 use knowledge_desktop_lib::infra::ai::{manifest::MODEL_CATALOG,downloader::verify_installed_model};
 use sha2::{Sha256,Digest};
 let d=tempdir().unwrap();let bytes=b"OTHER000where-a-model-should-be";let mut entry=MODEL_CATALOG[0].clone();
 entry.expected_bytes=bytes.len() as u64;entry.sha256=Box::leak(hex::encode(Sha256::digest(bytes)).into_boxed_str());
 let dir=d.path().join("models").join(entry.id);fs::create_dir_all(&dir).unwrap();fs::write(dir.join(entry.filename),bytes).unwrap();
 assert!(verify_installed_model(d.path(),&entry).is_err());
}

#[test]
fn corrupt_live_catalog_file_aborts_restore_and_keeps_safety_archive() {
 use knowledge_desktop_lib::infra::{backup::create_backup_archive,ai::manifest::MODEL_CATALOG};
 let d=tempdir().unwrap();let b=boot(d.path());let old=b.db.current_meta().unwrap().generation_id;
 let archive=d.path().join("preinstall.knowledgebackup");create_backup_archive(&b,&archive,"manual",false).unwrap();
 let entry=&MODEL_CATALOG[0];let dir=b.data_dir.join("models").join(entry.id);fs::create_dir_all(&dir).unwrap();
 fs::write(dir.join(entry.filename),b"GGUFfake").unwrap();let service=SettingsService::new(b.clone(),Arc::new(LocalAiRuntime::new()));
 assert!(service.restore_backup_transition(&archive).is_err());assert_eq!(b.db.current_meta().unwrap().generation_id,old);
 assert_eq!(fs::read_dir(b.data_dir.join("safety_backups")).unwrap().count(),1);
}

