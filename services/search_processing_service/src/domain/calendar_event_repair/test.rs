use std::sync::Mutex;

use super::*;

#[derive(Default)]
struct FakeIndex {
    events: Vec<String>,
    deletes: Mutex<Vec<Vec<String>>>,
    refuse_deletes: bool,
}

impl FakeIndex {
    fn holding(events: &[Uuid]) -> Self {
        let mut events: Vec<String> = events.iter().map(Uuid::to_string).collect();
        events.sort();
        Self {
            events,
            ..Self::default()
        }
    }

    fn deletes(&self) -> Vec<Vec<String>> {
        self.deletes.lock().unwrap().clone()
    }
}

impl CalendarEventIndex for FakeIndex {
    async fn page_after(
        &self,
        after_event_id: Option<&str>,
        limit: PageSize,
    ) -> Result<Vec<String>, CalendarEventIndexError> {
        Ok(self
            .events
            .iter()
            .filter(|id| after_event_id.is_none_or(|after| id.as_str() > after))
            .take(usize::from(limit.get()))
            .cloned()
            .collect())
    }

    async fn delete(
        &self,
        event_ids: &[String],
    ) -> Result<CalendarEventDelete, CalendarEventIndexError> {
        if self.refuse_deletes {
            return Err(CalendarEventIndexError::Refused("cluster block".to_owned()));
        }
        self.deletes.lock().unwrap().push(event_ids.to_vec());
        Ok(CalendarEventDelete {
            deleted: event_ids.len(),
            not_found: 0,
        })
    }
}

struct FakeRows {
    events: HashSet<Uuid>,
    lookups: Mutex<Vec<Vec<Uuid>>>,
}

impl FakeRows {
    fn holding(events: &[Uuid]) -> Self {
        Self {
            events: events.iter().copied().collect(),
            lookups: Mutex::default(),
        }
    }
}

impl CalendarEventRows for Arc<FakeRows> {
    async fn existing_events(&self, event_ids: &[Uuid]) -> Result<HashSet<Uuid>, Report> {
        self.lookups.lock().unwrap().push(event_ids.to_vec());
        Ok(event_ids
            .iter()
            .copied()
            .filter(|id| self.events.contains(id))
            .collect())
    }
}

fn open_gate() -> BackfillGate {
    let (_tx, rx) = tokio::sync::watch::channel(false);
    BackfillGate::new(4, rx)
}

impl CalendarEventIndex for Arc<FakeIndex> {
    async fn page_after(
        &self,
        after_event_id: Option<&str>,
        limit: PageSize,
    ) -> Result<Vec<String>, CalendarEventIndexError> {
        (**self).page_after(after_event_id, limit).await
    }

    async fn delete(
        &self,
        event_ids: &[String],
    ) -> Result<CalendarEventDelete, CalendarEventIndexError> {
        (**self).delete(event_ids).await
    }
}

#[tokio::test]
async fn dry_run_defaults_to_true_and_counts_orphans_without_deleting() {
    let live = Uuid::from_u128(1);
    let orphan = Uuid::from_u128(2);
    let index = Arc::new(FakeIndex::holding(&[live, orphan]));
    let replica = Arc::new(FakeRows::holding(&[live]));
    let primary = Arc::new(FakeRows::holding(&[live]));
    let repair = DeletedCalendarEventRepair::new(index.clone(), replica, primary, open_gate());
    let progress = Arc::new(JobProgress::detached());

    let req: DeletedCalendarEventRepairRequest = serde_json::from_str("{}").unwrap();
    assert!(req.dry_run);
    let receipt = repair
        .repair(req, progress.clone(), CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(receipt.enqueued, 2);
    assert!(index.deletes().is_empty());
    let snap = progress.local_progress();
    assert_eq!(snap.enqueued, 2);
    assert_eq!(snap.missing, 1);
    assert_eq!(snap.updated, 0);
}

#[tokio::test]
async fn primary_confirmation_keeps_newly_created_event_absent_from_lagging_replica() {
    let on_both = Uuid::from_u128(1);
    let new_on_primary = Uuid::from_u128(2);
    let true_orphan = Uuid::from_u128(3);
    let index = Arc::new(FakeIndex::holding(&[on_both, new_on_primary, true_orphan]));
    let replica = Arc::new(FakeRows::holding(&[on_both]));
    let primary = Arc::new(FakeRows::holding(&[on_both, new_on_primary]));
    let repair = DeletedCalendarEventRepair::new(
        index.clone(),
        replica.clone(),
        primary.clone(),
        open_gate(),
    );
    let progress = Arc::new(JobProgress::detached());

    repair
        .repair(
            DeletedCalendarEventRepairRequest {
                dry_run: false,
                page_size: Some(PageSize::try_from(2u16).unwrap()),
                events_per_second: NonZeroU32::new(100_000),
                ..Default::default()
            },
            progress.clone(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(index.deletes(), vec![vec![true_orphan.to_string()]]);
    let snap = progress.local_progress();
    assert_eq!(snap.enqueued, 3);
    assert_eq!(snap.missing, 1);
    assert_eq!(snap.updated, 1);
}
