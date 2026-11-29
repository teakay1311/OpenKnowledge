use super::downloader::settle_download;
use super::manifest::{record_download,DownloadState,MODEL_CATALOG};
use crate::{app_services::bootstrap::AppBootstrap,domain::types::DomainError};
use std::fs;
use std::sync::{Arc, Barrier,atomic::{AtomicBool,Ordering}};

#[test]
fn all_download_states_refresh_pinned_identity_and_preserve_current_verification(){
    let root=tempfile::tempdir().unwrap();
    let boot=AppBootstrap::start(&root.path().join("data"),&root.path().join("cache")).unwrap();
    let db=boot.db.lock_writer().unwrap();let entry=&MODEL_CATALOG[0];
    for state in [DownloadState::Downloading,DownloadState::Complete,DownloadState::Failed{transfer:"paused",integrity:None,compatibility:None,durable:37,error:"paused"}]{
        let complete=matches!(state,DownloadState::Complete);
        db.execute("INSERT OR REPLACE INTO model_installations(model_id,manifest_revision,expected_sha256,expected_bytes,integrity_state,installation_state,compatibility_state,durable_bytes,updated_at) VALUES (?1,'old','old',8,'valid','present','compatible',8,1)",[entry.id]).unwrap();
        record_download(&db,entry,state,2).unwrap();
        let row=db.query_row("SELECT manifest_revision, expected_sha256, expected_bytes, integrity_state, installation_state, compatibility_state FROM model_installations WHERE model_id=?1",[entry.id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,u64>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?))).unwrap();
        assert_eq!((row.0.as_str(),row.1.as_str(),row.2),(entry.revision,entry.sha256,entry.expected_bytes));
        let expected=if complete {("valid","present","compatible")}else{("unchecked","absent","unknown")};
        assert_eq!((row.3.as_str(),row.4.as_str(),row.5.as_str()),expected);
    }
    record_download(&db,entry,DownloadState::Complete,3).unwrap();record_download(&db,entry,DownloadState::Downloading,4).unwrap();
    let current:bool=db.query_row("SELECT integrity_state='valid' AND compatibility_state='compatible' AND installation_state='present' AND durable_bytes=expected_bytes FROM model_installations WHERE model_id=?1",[entry.id],|r|r.get(0)).unwrap();assert!(current);
}

#[test]
fn cancel_after_worker_pauses_discards_partial_before_final_state(){
    let d=tempfile::tempdir().unwrap();let entry=&MODEL_CATALOG[0];let downloads=d.path().join("downloads");
    fs::create_dir(&downloads).unwrap();let installed=d.path().join("installed.gguf");fs::write(&installed,b"installed").unwrap();
    let part=downloads.join(format!("{}.part",entry.filename));let ckpt=downloads.join(format!("{}.ckpt.json",entry.filename));
    fs::write(&part,b"partial").unwrap();fs::write(&ckpt,b"checkpoint").unwrap();
    let barrier=Arc::new(Barrier::new(2));let cancel=Arc::new(AtomicBool::new(false));
    let worker={let barrier=barrier.clone();let cancel=cancel.clone();let downloads=downloads.clone();std::thread::spawn(move||{
        let paused=Err(DomainError::new("PAUSED","model download paused",true));
        barrier.wait();barrier.wait();
        settle_download(paused,cancel.load(Ordering::SeqCst),&downloads,entry).unwrap_err().code
    })};barrier.wait();cancel.store(true,Ordering::SeqCst);barrier.wait();
    assert_eq!(worker.join().unwrap(),"CANCELLED");assert!(!part.exists());assert!(!ckpt.exists());assert_eq!(fs::read(&installed).unwrap(),b"installed");
    assert_eq!(settle_download(Ok(installed.clone()),true,&downloads,entry).unwrap(),installed);
}
