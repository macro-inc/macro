use super::*;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// Answers from a script and records every call by link name.
#[derive(Default)]
struct Script {
    names: HashMap<Uuid, &'static str>,
    states: HashMap<Uuid, LinkRecheck>,
    /// Message ids each queue call leaves out, as already settled.
    settled_before_queue: Vec<Uuid>,
    refused_queues: Vec<Uuid>,
    progress: Mutex<VecDeque<BatchProgress>>,
    calls: Mutex<Vec<String>>,
}

impl Script {
    fn link(&mut self, name: &'static str, state: impl FnOnce(MailboxKey) -> LinkRecheck) -> Uuid {
        let link_id = macro_uuid::generate_uuid_v7();
        self.names.insert(link_id, name);
        self.states.insert(
            link_id,
            state(MailboxKey {
                link_id,
                sync_generation: 1,
                grant_generation: 1,
            }),
        );
        link_id
    }

    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

fn candidates(recoverable: usize, other: usize) -> Vec<Candidate> {
    (0..recoverable + other)
        .map(|index| Candidate {
            message_id: macro_uuid::generate_uuid_v7(),
            recoverable: index < recoverable,
        })
        .collect()
}

fn due(candidates: Vec<Candidate>) -> impl FnOnce(MailboxKey) -> LinkRecheck {
    move |mailbox| LinkRecheck::Due {
        mailbox,
        candidates,
    }
}

impl UnlistedRecheckRepository for Arc<Script> {
    async fn outlook_links(&self) -> Result<Vec<Uuid>, MailboxError> {
        Ok(self.names.keys().copied().collect())
    }

    async fn link_recheck(&self, link_id: Uuid) -> Result<LinkRecheck, MailboxError> {
        self.record(format!("check {}", self.names[&link_id]));
        Ok(self.states[&link_id].clone())
    }

    async fn queue_batch(
        &self,
        mailbox: MailboxKey,
        message_ids: &[Uuid],
    ) -> Result<Option<Vec<String>>, MailboxError> {
        self.record(format!(
            "queue {} {}",
            self.names[&mailbox.link_id],
            message_ids.len()
        ));
        if self.refused_queues.contains(&mailbox.link_id) {
            return Ok(None);
        }
        Ok(Some(
            message_ids
                .iter()
                .filter(|id| !self.settled_before_queue.contains(id))
                .map(|id| format!("provider-{id}"))
                .collect(),
        ))
    }

    async fn batch_progress(
        &self,
        mailbox: MailboxKey,
        provider_ids: &[String],
    ) -> Result<BatchProgress, MailboxError> {
        self.record(format!(
            "progress {} {}",
            self.names[&mailbox.link_id],
            provider_ids.len()
        ));
        Ok(self
            .progress
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(BatchProgress::Done {
                settled: 0,
                abandoned: 0,
            }))
    }
}

fn service(script: &Arc<Script>, batch_size: usize) -> UnlistedRecheckService<Arc<Script>> {
    UnlistedRecheckService::new(script.clone(), batch_size)
}

#[tokio::test(start_paused = true)]
async fn each_batch_finishes_before_the_next_is_queued_and_the_counts_add_up() {
    let mut script = Script::default();
    let link = script.link("big", due(candidates(3, 2)));
    *script.progress.get_mut().unwrap() = VecDeque::from([
        BatchProgress::Running { pending: 2 },
        BatchProgress::Done {
            settled: 2,
            abandoned: 0,
        },
        BatchProgress::Done {
            settled: 1,
            abandoned: 1,
        },
        BatchProgress::Done {
            settled: 0,
            abandoned: 0,
        },
    ]);
    let script = Arc::new(script);

    let results = service(&script, 2)
        .run(vec![link], 1, RecheckMode::Apply)
        .await;

    assert_eq!(
        script.calls(),
        [
            "check big",
            "queue big 2",
            "progress big 2",
            "progress big 2",
            "queue big 2",
            "progress big 2",
            "queue big 1",
            "progress big 1",
        ]
    );
    let report = results[0].1.as_ref().unwrap();
    assert_eq!(report.outcome, LinkOutcome::Rechecked);
    assert_eq!(
        report.counts,
        RecheckCounts {
            recoverable: 3,
            other: 2,
            batches: 3,
            queued: 5,
            settled: 3,
            found: 1,
            abandoned: 1,
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_dry_run_counts_the_candidates_and_queues_nothing() {
    let mut script = Script::default();
    let link = script.link("big", due(candidates(4, 1)));
    let script = Arc::new(script);

    let results = service(&script, 2)
        .run(vec![link], 1, RecheckMode::Verify)
        .await;

    assert_eq!(script.calls(), ["check big"]);
    let report = results[0].1.as_ref().unwrap();
    assert_eq!(report.outcome, LinkOutcome::Planned);
    assert_eq!(
        report.counts,
        RecheckCounts {
            recoverable: 4,
            other: 1,
            ..RecheckCounts::default()
        }
    );
}

#[tokio::test(start_paused = true)]
async fn links_that_cannot_or_need_not_be_rechecked_are_left_alone() {
    let mut script = Script::default();
    let links = [
        script.link("gmail", |_| LinkRecheck::NotOutlook),
        script.link("paused", |_| LinkRecheck::Inactive),
        script.link("undiscovered", |_| LinkRecheck::Undiscovered),
        script.link("importing", |_| LinkRecheck::Importing),
        script.link("clean", due(Vec::new())),
    ];
    let script = Arc::new(script);

    let results = service(&script, 2)
        .run(links.to_vec(), 1, RecheckMode::Apply)
        .await;

    let outcomes: Vec<LinkOutcome> = results
        .into_iter()
        .map(|(_, result)| result.unwrap().outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            LinkOutcome::NotOutlook,
            LinkOutcome::Inactive,
            LinkOutcome::Undiscovered,
            LinkOutcome::Importing,
            LinkOutcome::Clean,
        ]
    );
    assert!(
        script.calls().iter().all(|call| call.starts_with("check")),
        "nothing is queued: {:?}",
        script.calls()
    );
}

#[tokio::test(start_paused = true)]
async fn a_link_that_changed_before_its_first_batch_stops_there() {
    let mut script = Script::default();
    let link = script.link("reconnected", due(candidates(1, 2)));
    script.refused_queues.push(link);
    let script = Arc::new(script);

    let results = service(&script, 2)
        .run(vec![link], 1, RecheckMode::Apply)
        .await;

    assert_eq!(script.calls(), ["check reconnected", "queue reconnected 2"]);
    assert_eq!(results[0].1.as_ref().unwrap().outcome, LinkOutcome::Changed);
}

#[tokio::test(start_paused = true)]
async fn an_interrupted_batch_ends_the_link_with_the_finished_batches_counted() {
    let mut script = Script::default();
    let link = script.link("paused", due(candidates(4, 0)));
    *script.progress.get_mut().unwrap() = VecDeque::from([
        BatchProgress::Done {
            settled: 2,
            abandoned: 0,
        },
        BatchProgress::Interrupted,
    ]);
    let script = Arc::new(script);

    let results = service(&script, 2)
        .run(vec![link], 1, RecheckMode::Apply)
        .await;

    assert_eq!(
        script.calls(),
        [
            "check paused",
            "queue paused 2",
            "progress paused 2",
            "queue paused 2",
            "progress paused 2",
        ]
    );
    let report = results[0].1.as_ref().unwrap();
    assert_eq!(report.outcome, LinkOutcome::Interrupted);
    assert_eq!(report.counts.batches, 1);
    assert_eq!(report.counts.settled, 2);
}

#[tokio::test(start_paused = true)]
async fn a_batch_whose_messages_were_all_settled_meanwhile_waits_for_nothing() {
    let mut script = Script::default();
    let gone = candidates(2, 0);
    script
        .settled_before_queue
        .extend(gone.iter().map(|c| c.message_id));
    let link = script.link("settled", due(gone));
    let script = Arc::new(script);

    let results = service(&script, 2)
        .run(vec![link], 1, RecheckMode::Apply)
        .await;

    assert_eq!(script.calls(), ["check settled", "queue settled 2"]);
    let report = results[0].1.as_ref().unwrap();
    assert_eq!(report.outcome, LinkOutcome::Rechecked);
    assert_eq!(report.counts.queued, 0);
    assert_eq!(report.counts.batches, 1);
}
