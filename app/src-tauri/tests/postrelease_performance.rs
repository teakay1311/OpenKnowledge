use knowledge_desktop_lib::{app_services::{bootstrap::AppBootstrap, library_service::LibraryService}, domain::types::SYSTEM_UNCLASSIFIED_FOLDER_ID};
use rusqlite::{params, ffi, Transaction};
use sha2::{Digest, Sha256};
use std::{sync::{Arc, atomic::{AtomicUsize, Ordering}}, time::Instant};

static STATEMENTS: AtomicUsize = AtomicUsize::new(0);
static ISSUE_VM_STEPS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn count_statement(_: u32, _: *mut std::ffi::c_void, _: *mut std::ffi::c_void, _: *mut std::ffi::c_void) -> i32 {
    STATEMENTS.fetch_add(1, Ordering::Relaxed); 0
}

unsafe extern "C" fn count_legacy_issue_lookup(
    event: u32,
    _: *mut std::ffi::c_void,
    statement: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
) -> i32 {
    if event == ffi::SQLITE_TRACE_STMT as u32 {
        STATEMENTS.fetch_add(1, Ordering::Relaxed);
    } else if event == ffi::SQLITE_TRACE_PROFILE as u32 {
        // SAFETY: SQLite supplies the live statement and NUL-terminated SQL in this callback.
        let stmt = statement.cast::<ffi::sqlite3_stmt>();
        let sql = unsafe { ffi::sqlite3_sql(stmt) };
        if !sql.is_null() && unsafe { std::ffi::CStr::from_ptr(sql) }.to_bytes()
            .windows(b"FROM review_issues i".len()).any(|part| part == b"FROM review_issues i")
        {
            let steps = unsafe { ffi::sqlite3_stmt_status(stmt, ffi::SQLITE_STMTSTATUS_VM_STEP, 1) };
            ISSUE_VM_STEPS.fetch_add(steps as usize, Ordering::Relaxed);
        }
    }
    0
}

#[test]
#[ignore = "explicit isolated performance measurement, not a smoke test"]
fn snapshot_query_count_and_timing() {
    let counts = [measure_snapshot_queries(false), measure_snapshot_queries(true)];
    for (with_history, counts_by_size) in [false, true].into_iter().zip(counts) {
        let statement_count = counts_by_size[0][0];
        assert!(counts_by_size.iter().flatten().all(|count| *count == statement_count && *count <= 10),
            "summary queries must be batched with_history={with_history}: {counts_by_size:?}");
    }
    measure_legacy_ocr_issues();
}

fn measure_legacy_ocr_issues() {
    let mut lookup_steps = Vec::new();
    for issue_count in [0, 1, 10, 100, 1000, 3000] {
        let dir = tempfile::tempdir().unwrap();
        let boot = Arc::new(AppBootstrap::start(&dir.path().join("data"), &dir.path().join("cache")).unwrap());
        {
            let mut conn = boot.db.lock_writer().unwrap();
            let tx = conn.transaction().unwrap();
            for i in 0..10 {
                let id = format!("topic-{i}");
                tx.execute(
                    "INSERT INTO topics(id,folder_id,title,normalized_name,kind,created_at,updated_at)
                     VALUES (?1,?2,?1,?1,'structured',1,1)",
                    params![id, SYSTEM_UNCLASSIFIED_FOLDER_ID],
                ).unwrap();
                let chapter = format!("{id}-chapter");
                tx.execute(
                    "INSERT INTO entities(id,topic_id,kind,created_at,updated_at)
                     VALUES (?1,?2,'chapter',1,1)",
                    params![chapter, id],
                ).unwrap();
                tx.execute(
                    "INSERT INTO entities(id,topic_id,parent_id,kind,created_at,updated_at)
                     VALUES (?1,?2,?3,'summary',1,1)",
                    params![format!("{id}-summary"), id, chapter],
                ).unwrap();
            }
            let sha = "a".repeat(64);
            tx.execute(
                "INSERT INTO source_blobs(sha256,relative_path,byte_length,state,created_at)
                 VALUES (?1,?1,100,'ready',1)",
                [&sha],
            ).unwrap();
            for id in ["source-a", "source-b"] {
                tx.execute(
                    "INSERT INTO document_versions(id,blob_sha256,filename,format,byte_length,page_count,created_at)
                     VALUES (?1,?2,'same-name.pdf','pdf',100,2,1)",
                    params![id, sha],
                ).unwrap();
                tx.execute(
                    "INSERT INTO topic_documents(topic_id,source_version_id,linked_at,detached_at)
                     VALUES ('topic-0',?1,1,?2)",
                    params![id, (id == "source-b").then_some(2)],
                ).unwrap();
            }
            for i in 0..issue_count {
                let block = format!("pdf-p2-ocr-{i}");
                for source in ["source-a", "source-b"].into_iter().take(1 + i % 2) {
                    tx.execute(
                        "INSERT INTO coverage_ledger(id,topic_id,source_version_id,block_id,status,reason,updated_at)
                         VALUES (?1,'topic-0',?2,?3,'unresolved','low_ocr_confidence_0.50',1)",
                        params![format!("{source}-{i}"), source, block],
                    ).unwrap();
                }
                tx.execute(
                    "INSERT INTO review_issues(id,topic_id,kind,reason_code,title,detail,created_at,updated_at)
                     VALUES (?1,'topic-0','source','low_ocr_confidence_0.50',?2,'OCR',1,1)",
                    params![format!("issue-{i}"), format!("Vùng chưa thể trích xuất rõ ({block})")],
                ).unwrap();
            }
            tx.commit().unwrap();
            // SAFETY: the callback uses statement pointers only for the duration of each event.
            unsafe {
                ffi::sqlite3_trace_v2(conn.handle(), (ffi::SQLITE_TRACE_STMT | ffi::SQLITE_TRACE_PROFILE) as u32,
                    Some(count_legacy_issue_lookup), std::ptr::null_mut());
            }
        }
        STATEMENTS.store(0, Ordering::Relaxed);
        ISSUE_VM_STEPS.store(0, Ordering::Relaxed);
        let topics = LibraryService::new(boot.clone()).get_library_snapshot(None, None, None).unwrap();
        let count = STATEMENTS.load(Ordering::Relaxed);
        let steps = ISSUE_VM_STEPS.load(Ordering::Relaxed);
        {
            let conn = boot.db.lock_writer().unwrap();
            // SAFETY: unregister the callback before reusing the counter.
            unsafe { ffi::sqlite3_trace_v2(conn.handle(), 0, None, std::ptr::null_mut()); }
        }
        assert_eq!(count, 10, "legacy OCR issues={issue_count}");
        let topic = topics.iter().find(|topic| topic.id == "topic-0").unwrap();
        assert_eq!(topic.issues.len(), issue_count);
        for issue in &topic.issues {
            let index: usize = issue.id.strip_prefix("issue-").unwrap().parse().unwrap();
            let issue = serde_json::to_value(issue).unwrap();
            if index % 2 == 0 {
                assert_eq!(issue["source_context"]["source_version_id"], "source-a");
                assert_eq!(issue["source_context"]["locator"]["page"], 2);
                assert_eq!(issue["source_context"]["locator"]["rects"], serde_json::json!([]));
            } else {
                assert!(issue["source_context"].is_null());
            }
        }
        assert!(steps > 0, "the review issue query must be profiled");
        if issue_count >= 100 {
            lookup_steps.push(steps);
        }
        println!("BENCH legacy_ocr_issues={issue_count} statements={count} issue_vm_steps={steps}");
    }
    let [small, medium, large]: [usize; 3] = lookup_steps.try_into().unwrap();
    assert!(medium <= 20 * small && large <= 5 * medium,
        "legacy OCR lookup must scale with the issue count: {small}, {medium}, {large}");
}

fn measure_snapshot_queries(with_history: bool) -> Vec<Vec<usize>> {
    let mut counts_by_size = Vec::new();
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
                    if with_history {
                        seed_summary_history(&tx, &topic, &id, &summary, &revision, (i * 5 + chapter) % 6);
                    }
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
            if with_history {
                for topic in &result {
                    let ordinal: usize = topic.id.strip_prefix("topic-").unwrap().parse().unwrap();
                    let completed: Vec<_> = topic.entities.iter().filter(|entity| entity.kind == "summary")
                        .map(|entity| entity.completed).collect();
                    let expected: Vec<_> = (0..5).map(|chapter| matches!((ordinal * 5 + chapter) % 6, 0 | 1 | 3)).collect();
                    assert_eq!(completed, expected, "{}", topic.id);
                }
            }
            digest=hex::encode(Sha256::digest(serde_json::to_vec(&result).unwrap()));
        }
        times.sort_unstable();
        let median=times[3];let mut deviations=times.iter().map(|t|t.abs_diff(median)).collect::<Vec<_>>();deviations.sort_unstable();
        println!("BENCH with_history={with_history} size={size} median_us={median} mad_us={} max_us={} statements={counts:?} digest={digest}",deviations[3],times[6]);
        counts_by_size.push(counts);
        let conn=boot.db.lock_writer().unwrap();
        // SAFETY: remove the callback before the connection is dropped.
        unsafe { ffi::sqlite3_trace_v2(conn.handle(),0,None,std::ptr::null_mut()); }
    }
    counts_by_size
}

fn seed_summary_history(
    tx: &Transaction<'_>, topic: &str, chapter: &str, summary: &str, revision: &str, case: usize,
) {
    if case == 4 {
        return;
    }
    if matches!(case, 1 | 2) {
        let middle = format!("{revision}-middle");
        let latest = format!("{revision}-latest");
        let change = if case == 1 { "cosmetic" } else { "semantic" };
        tx.execute(
            "INSERT INTO content_revisions
             (id,entity_id,base_revision_id,origin,revision_class,payload_json,payload_hash,semantic_hash,created_at)
             VALUES (?1,?2,?3,'user',?4,'{\"fixture\":true}','hash','hash',2),
                    (?5,?2,?1,'user','metadata','{\"fixture\":true}','hash','hash',3)",
            params![&middle, summary, revision, change, &latest],
        ).unwrap();
        tx.execute("UPDATE entities SET current_revision_id=?1 WHERE id=?2", params![latest, summary]).unwrap();
    }
    if case == 5 {
        tx.execute("UPDATE entities SET status='suspended' WHERE id=?1", [summary]).unwrap();
    }
    let recorded_revision = (case != 3).then_some(revision);
    tx.execute(
        "INSERT INTO chapter_progress(chapter_id,topic_id,summary_revision_id,summary_completed_at) VALUES (?1,?2,?3,4)",
        params![chapter, topic, recorded_revision],
    ).unwrap();
}
