use super::*;

fn ids(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|label| label.to_string()).collect()
}

#[test]
fn a_first_sync_keeps_only_pending_labels_sorted_once() {
    let kept = kept_labels(ids(&["STARRED", "A", "STARRED"]), &ids(&["INBOX"]), None);
    assert_eq!(kept, ids(&["A", "STARRED"]));
}

#[test]
fn a_resync_changes_only_labels_where_gmail_disagrees_with_the_snapshot() {
    let snapshot = ResyncSnapshot {
        stored_labels: ids(&["INBOX", "UNREAD", "OLD"]),
        pending_labels: ids(&["P"]),
    };
    // Gmail agrees on INBOX (present) and NEW_LOCAL (absent from both, added
    // locally since the snapshot); it disagrees on UNREAD and OLD (removed)
    // and on STARRED (added).
    let kept = kept_labels(
        ids(&["Q"]),
        &ids(&["INBOX", "STARRED"]),
        Some((&snapshot, ids(&["INBOX", "UNREAD", "NEW_LOCAL"]))),
    );
    assert_eq!(kept, ids(&["INBOX", "NEW_LOCAL", "P", "Q"]));
}

#[derive(Default)]
struct Fake {
    calls: Vec<String>,
    pending: Vec<String>,
    stored: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
#[error("unused")]
struct Never;

impl LabelStatements for Fake {
    type Err = Never;

    async fn lock_thread_label_writes(&mut self, _: &[Uuid]) -> Result<(), Never> {
        unreachable!("not used")
    }
    async fn absent_from_thread(
        &mut self,
        _: Uuid,
        _: Uuid,
        _: &[String],
    ) -> Result<Vec<Uuid>, Never> {
        unreachable!("not used")
    }
    async fn carried_by_messages(
        &mut self,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<Vec<crate::statements::CarriedLabel>, Never> {
        unreachable!("not used")
    }
    async fn messages_changing_label(
        &mut self,
        _: Uuid,
        _: &[Uuid],
        _: &str,
        _: bool,
    ) -> Result<Vec<Uuid>, Never> {
        unreachable!("not used")
    }
    async fn pending_provider_label_ids(&mut self, _: Uuid) -> Result<Vec<String>, Never> {
        self.calls.push("pending".into());
        Ok(self.pending.clone())
    }
    async fn stored_provider_label_ids(&mut self, _: Uuid) -> Result<Vec<String>, Never> {
        self.calls.push("stored".into());
        Ok(self.stored.clone())
    }
    async fn insert_message_labels(
        &mut self,
        _: Uuid,
        _: Uuid,
        provider_label_ids: &[String],
        delete_old: bool,
        pending_provider_label_ids: &[String],
    ) -> anyhow::Result<()> {
        self.calls.push(format!(
            "insert {provider_label_ids:?} {delete_old} {pending_provider_label_ids:?}"
        ));
        Ok(())
    }
    async fn message_labels_in_bulk(
        &mut self,
        _: &[Uuid],
    ) -> anyhow::Result<std::collections::HashMap<Uuid, Vec<email_types::db::label::Label>>> {
        unreachable!("not used")
    }
}

#[tokio::test]
async fn a_first_sync_reads_no_stored_labels_and_replaces_the_rest() {
    let mut fake = Fake {
        pending: ids(&["UNREAD"]),
        ..Fake::default()
    };
    let kept = write_gmail_labels(&mut fake, Uuid::nil(), Uuid::nil(), &ids(&["INBOX"]), None)
        .await
        .unwrap();
    assert_eq!(kept, ids(&["UNREAD"]));
    assert_eq!(
        fake.calls,
        ["pending", r#"insert ["INBOX"] true ["UNREAD"]"#]
    );
}

#[tokio::test]
async fn a_resync_reads_stored_labels_after_pending_ones() {
    let snapshot = ResyncSnapshot {
        stored_labels: ids(&["INBOX"]),
        pending_labels: vec![],
    };
    let mut fake = Fake {
        stored: ids(&["INBOX"]),
        ..Fake::default()
    };
    let kept = write_gmail_labels(
        &mut fake,
        Uuid::nil(),
        Uuid::nil(),
        &ids(&["INBOX"]),
        Some(&snapshot),
    )
    .await
    .unwrap();
    assert_eq!(kept, ids(&["INBOX"]));
    assert_eq!(
        fake.calls,
        ["pending", "stored", r#"insert ["INBOX"] true ["INBOX"]"#]
    );
}
