//! Scheduling and shutdown of fenced per-account actors.
use super::*;
use std::collections::HashMap;
use tokio::{sync::oneshot, task::JoinHandle};

/// How often a replica looks for accounts to own.
pub(crate) const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

pub(super) struct RunningAccount {
    sync_generation: SyncGeneration,
    grant_generation: GrantGeneration,
    cancellation: CancellationToken,
    task: JoinHandle<()>,
}

impl Engine {
    /// Own accounts until shutdown: poll for bindings, run one actor per owned
    /// account on the engine's task tracker, and follow configuration changes
    /// once this replica has served an account.
    pub(crate) async fn run_scheduler(self: Arc<Self>) {
        let (first_binding, first_binding_seen) = oneshot::channel();
        if let Some(feed) = self.configuration.clone() {
            let engine = self.clone();
            let stopped = self.shutdown.clone();
            self.submission_tasks.spawn(async move {
                // The thirty-second poll discovers the first enrollment even
                // before LISTEN exists. Once needed, keep one listener.
                tokio::select! {
                    biased;
                    _ = stopped.cancelled() => return,
                    result = first_binding_seen => if result.is_err() { return; },
                }
                feed.follow(&|link| engine.wake_account(link), stopped)
                    .await;
            });
        }
        let mut first_binding = Some(first_binding);
        let mut interval = tokio::time::interval(POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut owners = HashMap::<Uuid, RunningAccount>::new();
        loop {
            tokio::select! {
                biased;
                _ = self.shutdown.cancelled() => break,
                _ = interval.tick() => {},
            }
            self.schedule_round(&mut owners, &mut first_binding).await;
        }
        for owner in owners.into_values() {
            owner.cancellation.cancel();
        }
    }

    #[tracing::instrument(skip_all, name = "imap.schedule_accounts", fields(
        scheduler.owned = tracing::field::Empty,
        scheduler.admitted = tracing::field::Empty,
        scheduler.new_candidates = tracing::field::Empty,
    ))]
    async fn schedule_round(
        self: &Arc<Self>,
        owners: &mut HashMap<Uuid, RunningAccount>,
        first_binding: &mut Option<oneshot::Sender<()>>,
    ) {
        let retained_links = owners
            .iter()
            .filter(|(_, owner)| !owner.task.is_finished())
            .map(|(link, _)| *link)
            .collect::<Vec<_>>();
        // Shutdown stops admission, even of a round whose query is running.
        let bindings = tokio::select! {
            biased;
            _ = self.shutdown.cancelled() => return,
            bindings = self.bindings(&retained_links) => bindings,
        };
        let bindings = match bindings {
            Ok(bindings) => bindings,
            Err(error) => {
                tracing::warn!(?error, "IMAP account scheduling unavailable");
                return;
            }
        };
        if self.shutdown.is_cancelled() {
            return;
        }
        start_listener_for_bindings(&bindings, first_binding);
        owners.retain(|link, owner| {
            let keep = !owner.task.is_finished()
                && bindings.iter().any(|binding| {
                    binding.link_id == *link
                        && binding.sync_generation == owner.sync_generation
                        && binding.grant_generation == owner.grant_generation
                });
            if !keep {
                owner.cancellation.cancel();
            }
            keep
        });
        let pending = pending_bindings(bindings, owners);
        let span = tracing::Span::current();
        span.record("scheduler.owned", owners.len());
        span.record("scheduler.admitted", pending.len());
        for binding in pending {
            let stopped = self.shutdown.child_token();
            let actor_stopped = stopped.clone();
            let engine = self.clone();
            let task = self.submission_tasks.spawn(async move {
                let _ = engine
                    .run_account(binding, actor_stopped)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, link_id = %binding.link_id, "IMAP account stopped");
                    });
            });
            owners.insert(
                binding.link_id,
                RunningAccount {
                    sync_generation: binding.sync_generation,
                    grant_generation: binding.grant_generation,
                    cancellation: stopped,
                    task,
                },
            );
        }
    }
}

// This is a one-way signal: a replica that has ever served an account keeps
// listening even if the next scheduler round is empty.
pub(super) fn start_listener_for_bindings(
    bindings: &[Binding],
    first_binding: &mut Option<oneshot::Sender<()>>,
) {
    if !bindings.is_empty()
        && let Some(start) = first_binding.take()
    {
        let _ = start.send(());
    }
}

// Select the entire pending batch before adding new actors to the owner map.
pub(super) fn pending_bindings(
    bindings: Vec<Binding>,
    owners: &HashMap<Uuid, RunningAccount>,
) -> Vec<Binding> {
    let new = bindings
        .iter()
        .filter(|binding| !owners.contains_key(&binding.link_id))
        .count();
    tracing::Span::current().record("scheduler.new_candidates", new);
    bindings
        .into_iter()
        .filter(|binding| !owners.contains_key(&binding.link_id))
        .take(AccountCapacity::DEFAULT.new_admissions(owners.len()))
        .collect()
}

#[cfg(test)]
mod test;
