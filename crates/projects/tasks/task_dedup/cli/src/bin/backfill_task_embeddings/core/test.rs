use std::cell::{Cell, RefCell};

use super::*;

#[derive(Default)]
struct Fake {
    selections: RefCell<Vec<(bool, Option<i64>)>>,
    written: RefCell<Vec<String>>,
    clears: Cell<usize>,
}

impl ListTasks for Fake {
    async fn list_tasks(&self, selection: Selection) -> Result<Vec<String>> {
        self.selections
            .borrow_mut()
            .push((selection.force, selection.limit));
        Ok(vec!["first".into(), "fails".into(), "last".into()])
    }
}

impl WriteEmbeddings for Fake {
    async fn embed_and_store(&self, document_id: &str) -> Result<(), EmbeddingFailure> {
        if document_id == "fails" {
            return Err(EmbeddingFailure::Store);
        }
        self.written.borrow_mut().push(document_id.into());
        Ok(())
    }
}

impl ClearVectors for Fake {
    async fn clear_vectors(&self) -> Result<()> {
        self.clears.set(self.clears.get() + 1);
        Ok(())
    }
}

#[tokio::test]
async fn preview_selects_tasks_without_embedding_or_clearing() {
    let fake = Fake::default();
    let report = backfill(
        &fake,
        None::<&Fake>,
        Selection {
            force: true,
            limit: Some(3),
        },
        NonZeroUsize::MIN,
        |_, _, _| panic!("preview reported a mutation"),
    )
    .await
    .expect("preview");

    assert_eq!(report, Report::DryRun { selected: 3 });
    assert_eq!(*fake.selections.borrow(), [(true, Some(3))]);
    assert!(fake.written.borrow().is_empty());
    assert_eq!(fake.clears.get(), 0);
}

#[tokio::test]
async fn execute_keeps_processing_after_an_embedding_failure() {
    let fake = Fake::default();
    let mut progress = Vec::new();
    let report = backfill(
        &fake,
        Some(&fake),
        Selection {
            force: false,
            limit: None,
        },
        NonZeroUsize::MIN,
        |done, total, result| progress.push((done, total, result)),
    )
    .await
    .expect("execute");

    assert_eq!(
        report,
        Report::Execute {
            selected: 3,
            succeeded: 2,
            failed: 1
        }
    );
    assert_eq!(*fake.written.borrow(), ["first", "last"]);
    assert_eq!(
        progress,
        [
            (1, 3, Ok(())),
            (2, 3, Err(EmbeddingFailure::Store)),
            (3, 3, Ok(()))
        ]
    );
    assert_eq!(fake.clears.get(), 0);
}

#[tokio::test]
async fn clear_only_truncates_vectors() {
    let fake = Fake::default();
    assert_eq!(clear(&fake).await.expect("clear"), Report::Clear);
    assert_eq!(fake.clears.get(), 1);
    assert!(fake.selections.borrow().is_empty());
    assert!(fake.written.borrow().is_empty());
}
