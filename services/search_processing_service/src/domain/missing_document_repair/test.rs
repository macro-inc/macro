use std::sync::Mutex;

use super::*;
use crate::domain::jobs::DetachedProgress;

fn document(id: &str, file_type: &str) -> LiveDocument {
    LiveDocument {
        id: id.to_owned(),
        file_type: file_type.to_owned(),
    }
}

/// Live documents in id order, paged as the database pages them. Records the
/// cursor of each page.
#[derive(Default)]
struct FakeLive {
    documents: Vec<LiveDocument>,
    pages_after: Mutex<Vec<Option<String>>>,
}

impl LiveDocuments for FakeLive {
    async fn page_after(
        &self,
        after_document_id: Option<&str>,
        limit: PageSize,
    ) -> Result<Vec<LiveDocument>, Report> {
        self.pages_after
            .lock()
            .unwrap()
            .push(after_document_id.map(str::to_owned));
        Ok(self
            .documents
            .iter()
            .filter(|document| after_document_id.is_none_or(|after| document.id.as_str() > after))
            .take(usize::from(limit.get()))
            .cloned()
            .collect())
    }
}

/// The documents index, holding a parent for each id in `indexed`.
struct FakeIndex {
    indexed: HashSet<String>,
    fail: bool,
}

impl DocumentIndex for FakeIndex {
    async fn indexed(&self, document_ids: &[String]) -> Result<HashSet<String>, Report> {
        if self.fail {
            return Err(Report::new(std::io::Error::other("shard failed")).into_dynamic());
        }
        Ok(document_ids
            .iter()
            .filter(|id| self.indexed.contains(*id))
            .cloned()
            .collect())
    }
}

/// Records each batch it is asked to queue, and refuses `refuse` of each.
#[derive(Default)]
struct FakeQueue {
    batches: Mutex<Vec<Vec<String>>>,
    refuse: usize,
}

impl FakeQueue {
    fn batches(&self) -> Vec<Vec<String>> {
        self.batches.lock().unwrap().clone()
    }
}

impl FullIndexQueue for FakeQueue {
    async fn queue(&self, document_ids: &[String]) -> Result<QueuedFullIndexes, Report> {
        self.batches.lock().unwrap().push(document_ids.to_vec());
        let refused = self.refuse.min(document_ids.len());
        Ok(QueuedFullIndexes {
            queued: document_ids.len() - refused,
            not_queued: refused,
            skipped: 0,
        })
    }
}

/// Five live documents. The index lacks `doc-b` and `doc-d`.
fn live() -> FakeLive {
    FakeLive {
        documents: vec![
            document("doc-a", "pdf"),
            document("doc-b", "pdf"),
            document("doc-c", "md"),
            document("doc-d", "docx"),
            document("doc-e", "pdf"),
        ],
        ..FakeLive::default()
    }
}

fn index() -> FakeIndex {
    FakeIndex {
        indexed: ["doc-a", "doc-c", "doc-e"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        fail: false,
    }
}

fn repair(
    index: FakeIndex,
    queue: FakeQueue,
) -> MissingDocumentRepair<FakeLive, FakeIndex, FakeQueue> {
    MissingDocumentRepair::new(live(), index, queue, BackfillGate::open(1))
}

fn request(dry_run: bool, page_size: u16) -> MissingDocumentRepairRequest {
    MissingDocumentRepairRequest {
        dry_run,
        page_size: Some(PageSize::try_from(page_size).unwrap()),
        ..MissingDocumentRepairRequest::default()
    }
}

#[test]
fn a_request_without_dry_run_is_a_dry_run() {
    let req: MissingDocumentRepairRequest = serde_json::from_str("{}").unwrap();
    assert!(req.dry_run);

    let req: MissingDocumentRepairRequest =
        serde_json::from_str(r#"{"dry_run": false, "queued_per_second": 5}"#).unwrap();
    assert!(!req.dry_run);
    assert_eq!(req.queued_per_second.map(NonZeroU32::get), Some(5));
}

#[test]
fn a_page_counts_its_missing_documents_by_file_type_and_names_ten() {
    let missing: Vec<LiveDocument> = (0..12)
        .map(|i| {
            document(
                &format!("doc-{i:02}"),
                if i % 3 == 0 { "docx" } else { "pdf" },
            )
        })
        .collect();
    let missing: Vec<&LiveDocument> = missing.iter().collect();

    assert_eq!(missing_by_type(&missing), "docx:4,pdf:8");
    let sample = missing_sample(&missing);
    assert_eq!(sample.split(',').count(), 10);
    assert!(sample.starts_with("doc-00,doc-01,"));
}

#[tokio::test(start_paused = true)]
async fn a_dry_run_counts_the_documents_the_index_lacks_and_queues_nothing() {
    let repair = repair(index(), FakeQueue::default());
    let progress = Arc::new(JobProgress::detached());

    let receipt = repair
        .repair(request(true, 2), progress.clone(), CancellationToken::new())
        .await
        .unwrap();

    assert!(repair.queue.batches().is_empty());
    assert_eq!(receipt.enqueued, 5);
    assert_eq!(
        progress.local_progress(),
        DetachedProgress {
            enqueued: 5,
            cursor: Some("doc-e".to_owned()),
            updated: 0,
            missing: 2,
            failed: 0,
            not_queued: 0,
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_run_queues_a_full_index_of_each_document_the_index_lacks() {
    let repair = repair(index(), FakeQueue::default());
    let progress = Arc::new(JobProgress::detached());

    repair
        .repair(
            request(false, 2),
            progress.clone(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(
        repair.queue.batches(),
        [vec!["doc-b".to_owned()], vec!["doc-d".to_owned()]]
    );
    assert_eq!(
        repair.live.pages_after.lock().unwrap().clone(),
        [
            None,
            Some("doc-b".to_owned()),
            Some("doc-d".to_owned()),
            Some("doc-e".to_owned()),
        ]
    );
    let progress = progress.local_progress();
    assert_eq!((progress.updated, progress.missing), (2, 2));
}

#[tokio::test(start_paused = true)]
async fn a_run_resumes_after_the_cursor_it_is_given() {
    let repair = repair(index(), FakeQueue::default());
    let req = MissingDocumentRepairRequest {
        after_document_id: Some("doc-c".to_owned()),
        ..request(false, 500)
    };

    repair
        .repair(
            req,
            Arc::new(JobProgress::detached()),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(repair.queue.batches(), [vec!["doc-d".to_owned()]]);
}

#[tokio::test(start_paused = true)]
async fn refused_full_indexes_fail_the_job_after_the_walk() {
    let repair = repair(
        index(),
        FakeQueue {
            refuse: 1,
            ..FakeQueue::default()
        },
    );
    let progress = Arc::new(JobProgress::detached());

    let receipt = repair
        .repair(
            request(false, 500),
            progress.clone(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(receipt.not_queued, 1);
    assert_eq!(progress.local_progress().not_queued, 1);
    assert_eq!(progress.local_progress().cursor, Some("doc-e".to_owned()));
}

#[tokio::test(start_paused = true)]
async fn an_index_that_cannot_answer_stops_the_job_before_queueing() {
    let repair = repair(
        FakeIndex {
            fail: true,
            ..index()
        },
        FakeQueue::default(),
    );

    let result = repair
        .repair(
            request(false, 500),
            Arc::new(JobProgress::detached()),
            CancellationToken::new(),
        )
        .await;

    assert!(matches!(result, Err(BackfillError::Index(_))));
    assert!(repair.queue.batches().is_empty());
}

#[tokio::test(start_paused = true)]
async fn queueing_keeps_to_the_requested_pace() {
    let repair = repair(
        FakeIndex {
            indexed: HashSet::new(),
            fail: false,
        },
        FakeQueue::default(),
    );
    let req = MissingDocumentRepairRequest {
        queued_per_second: NonZeroU32::new(1),
        ..request(false, 500)
    };
    let started = Instant::now();

    repair
        .repair(
            req,
            Arc::new(JobProgress::detached()),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    // Five queued at one a second: the first page waits five seconds before
    // the walk reads past its end.
    assert!(started.elapsed() >= Duration::from_secs(5));
}
