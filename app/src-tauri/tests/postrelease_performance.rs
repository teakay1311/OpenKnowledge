use knowledge_desktop_lib::{app_services::{bootstrap::AppBootstrap, library_service::LibraryService}, domain::types::SYSTEM_UNCLASSIFIED_FOLDER_ID};
use rusqlite::{params, ffi};
use sha2::{Digest, Sha256};
use std::{sync::{Arc, atomic::{AtomicUsize, Ordering}}, time::Instant};

static STATEMENTS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn count_statement(_: u32, _: *mut std::ffi::c_void, _: *mut std::ffi::c_void, _: *mut std::ffi::c_void) -> i32 {
    STATEMENTS.fetch_add(1, Ordering::Relaxed); 0
}

#[test]
#[ignore = "explicit isolated performance measurement, not a smoke test"]
fn snapshot_query_count_and_timing() {
    for size in [10, 100, 1000] {
        let dir = tempfile::tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        {
            let mut conn = boot.db.lock_writer().unwrap();
            let tx = conn.transaction().unwrap();
            for i in 0..size {
                let topic = format!("topic-{i:04}");
                tx.execute("INSERT INTO topics(id,folder_id,title,normalized_name,kind,created_at,updated_at) VALUES (?1,?2,?1,?1,'structured',1,1)",params![topic,SYSTEM_UNCLASSIFIED_FOLDER_ID]).unwrap();
                for chapter in 0..5 {
                    let id = format!("{topic}-chapter-{chapter}");
                    let summary = format!("{id}-summary");
                    let revision = format!("{summary}-revision");
                    tx.execute("INSERT INTO entities(id,topic_id,kind,sort_order,created_at,updated_at) VALUES (?1,?2,'chapter',?3,1,1)",params![id,topic,chapter]).unwrap();
                    tx.execute("INSERT INTO entities(id,topic_id,parent_id,kind,template_id,current_revision_id,created_at,updated_at) VALUES (?1,?2,?3,'summary','S-T08',?4,1,1)",params![summary,topic,id,revision]).unwrap();
                    tx.execute("INSERT INTO content_revisions(id,entity_id,origin,title,payload_json,payload_hash,semantic_hash,created_at) VALUES (?1,?2,'source',?2,'{\"template_id\":\"S-T08\",\"key_points\":[]}','hash','hash',1)",params![revision,summary]).unwrap();
                }
            }
            tx.commit().unwrap();
            // SAFETY: SQLite connection outlives the callback, which only touches a static atomic.
            unsafe { ffi::sqlite3_trace_v2(conn.handle(), ffi::SQLITE_TRACE_STMT as u32, Some(count_statement), std::ptr::null_mut()); }
        }
        let lib = LibraryService::new(boot.clone());
        for _ in 0..3 { lib.get_library_snapshot(None,None,None).unwrap(); }
        let mut times = Vec::new();
        let mut counts = Vec::new();
        let mut digest = String::new();
        for _ in 0..7 {
            STATEMENTS.store(0,Ordering::Relaxed);
            let started=Instant::now();
            let result=lib.get_library_snapshot(None,None,None).unwrap();
            times.push(started.elapsed().as_micros());counts.push(STATEMENTS.load(Ordering::Relaxed));
            assert_eq!(result.len(),size as usize);
            digest=hex::encode(Sha256::digest(serde_json::to_vec(&result).unwrap()));
        }
        times.sort_unstable();
        let median=times[3];let mut deviations=times.iter().map(|t|t.abs_diff(median)).collect::<Vec<_>>();deviations.sort_unstable();
        println!("BENCH size={size} median_us={median} mad_us={} max_us={} statements={counts:?} digest={digest}",deviations[3],times[6]);
        let conn=boot.db.lock_writer().unwrap();
        // SAFETY: remove the callback before the connection is dropped.
        unsafe { ffi::sqlite3_trace_v2(conn.handle(),0,None,std::ptr::null_mut()); }
    }
}
