use super::{models::*, ports::*};
use async_trait::async_trait;
use call_core::imports::CallImportService;
use macro_user_id::user_id::MacroUserIdStr;
use std::{sync::Arc, time::Duration};
use tracing::Instrument;
use uuid::Uuid;

/// Scopes tried in order; Granola accepts exactly one of these per key type.
const SCOPE_PREFERENCE: [Scope; 2] = [Scope::All, Scope::Workspace];
/// Reconcile work per pass, so one pass never monopolizes the worker.
const RECONCILE_BATCH: usize = 20;
/// Failed setups (no Business plan, revoked key) retry at this interval.
const SETUP_RETRY: chrono::Duration = chrono::Duration::hours(1);
/// Matches the reservation window in which another instance owns setup.
const SETUP_LEASE: chrono::Duration = chrono::Duration::minutes(2);
/// Consecutive failures before giving up a listing or an individual note.
pub const BACKFILL_PAGE_ATTEMPTS: i32 = 5;
/// Attempts at one webhook event before it is given up. With the backoff
/// (doubling from 10 s, capped at an hour) this spans about 16 hours.
pub const MAX_EVENT_ATTEMPTS: i32 = 24;
/// Keep cursor history bounded even if the provider always returns new tokens.
const BACKFILL_TRAVERSAL_LIMIT: usize = 4096;
/// Each note normally makes at least two provider requests.
const BACKFILL_NOTE_PACING: Duration = Duration::from_millis(500);
const BACKFILL_NOTE_BUDGET: Duration = Duration::from_secs(20);
const BACKFILL_LIST_BUDGET: Duration = Duration::from_secs(10);
/// The worker provides additional time to record progress and finish the lease.
pub const BACKFILL_PAGE_BUDGET: Duration = Duration::from_secs(120);

fn record_page_error(span: &tracing::Span, error_recorded: &mut bool) {
    if !*error_recorded {
        span.record("otel.status_code", "ERROR");
        *error_recorded = true;
    }
}

fn listing_failure_step(job: &BackfillJob, invalid_cursor: bool) -> BackfillStep {
    if invalid_cursor {
        if job.restarted {
            BackfillStep::GaveUp(GiveUpReason::InvalidCursor)
        } else {
            BackfillStep::RestartListing
        }
    } else if job.listing_failures + 1 >= BACKFILL_PAGE_ATTEMPTS {
        BackfillStep::GaveUp(GiveUpReason::ListingFailed)
    } else {
        BackfillStep::RetryListing
    }
}

/// A throttled attempt never counts toward giving up.
fn event_outcome(job: &Job, result: &Result<()>) -> EventOutcome {
    match result {
        Ok(()) => EventOutcome::Synced,
        Err(error) => match throttle_wait(error) {
            Some(wait) => EventOutcome::Throttled(wait),
            None if job.attempts >= MAX_EVENT_ATTEMPTS => EventOutcome::GaveUp,
            None => EventOutcome::Retry,
        },
    }
}

fn throttle_wait(error: &rootcause::Report) -> Option<Duration> {
    error
        .downcast_current_context::<RateLimited>()
        .map(|limited| {
            // Allow long provider cooldowns. Cap only waits beyond a week to
            // avoid turning an absurd header value into a permanent suspension.
            limited
                .retry_after
                .unwrap_or(Duration::from_secs(60))
                .min(Duration::from_secs(7 * 24 * 3600))
        })
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Plan {
    pub stop: Vec<Uuid>,
    pub start: Vec<MacroUserIdStr<'static>>,
}

/// Every user whose Granola connection gives API access (`holders`) should
/// have one active webhook at the widest scope; syncs whose connection went
/// away are stopped.
pub(crate) fn plan(
    holders: &[MacroUserIdStr<'static>],
    states: &[SyncState],
    now: chrono::DateTime<chrono::Utc>,
) -> Plan {
    let mut plan = Plan::default();
    for state in states {
        if state.enabled && !holders.contains(&state.user_id) {
            plan.stop.push(state.id);
        }
    }
    for user in holders {
        let Some(state) = states.iter().find(|s| &s.user_id == user) else {
            plan.start.push(user.clone());
            continue;
        };
        let due = if state.enabled {
            !SCOPE_PREFERENCE.contains(&state.scope)
        } else {
            match state.last_error {
                Some(SyncIssue::Stopped) => true,
                Some(_) => state.started_at < now - SETUP_RETRY,
                // A reservation that never finished; its owner likely exited.
                None => !state.has_endpoint && state.started_at < now - SETUP_LEASE,
            }
        };
        if due {
            plan.start.push(user.clone());
        }
    }
    plan
}

/// Sync follows the user's Granola connection; there are no user controls.
/// Webhook ingestion and reconciliation are the only entry points.
#[async_trait]
pub trait SyncService: Send + Sync {
    async fn receive(&self, id: Uuid, delivery: Delivery<'_>)
    -> std::result::Result<(), SyncError>;
    /// Process one queued delivery. Returns whether there was work.
    async fn tick(&self) -> Result<bool>;
    /// Start sync for newly connected accounts and stop it for removed ones.
    async fn reconcile(&self) -> Result<()>;
    /// The user just connected Granola: start their sync over on that
    /// connection. Reconcile cannot tell one Granola account from another,
    /// so without this a reconnect to a different account would keep the
    /// old account's webhook.
    async fn connected(&self, user: MacroUserIdStr<'static>) -> Result<()>;
    /// Import one page of a connection's note history. Returns whether there
    /// was a page to work on.
    async fn backfill(&self) -> Result<bool>;
}

pub struct Service<R, G, A, V> {
    pub repo: R,
    pub granola: G,
    pub accounts: A,
    pub verifier: V,
    pub calls: Arc<dyn CallImportService>,
    /// Gates history backfill per user; see [`BackfillRollout`].
    pub backfill_rollout: Arc<dyn BackfillRollout>,
    /// Public DCS origin, supplied by the composition root's existing config.
    pub public_url: String,
}

impl<R: SyncRepository, G: Granola, A: Accounts, V: DeliveryVerifier> Service<R, G, A, V> {
    async fn is_current(&self, connection: &Connection) -> Result<bool> {
        Ok(connection.enabled && self.accounts.connected(&connection.user_id).await?)
    }

    #[tracing::instrument(name = "granola.start_sync", skip_all, fields(scope), err(Display))]
    async fn start(&self, user: MacroUserIdStr<'static>) -> std::result::Result<(), SyncError> {
        if !self.accounts.connected(&user).await? {
            return Ok(());
        }
        let old = self.repo.by_user(&user).await?;
        let connection = Connection {
            id: macro_uuid::generate_uuid_v7(),
            user_id: user,
            namespace: old
                .as_ref()
                .map(|c| c.namespace)
                .unwrap_or_else(macro_uuid::generate_uuid_v7),
            scope: SCOPE_PREFERENCE[0],
            enabled: false,
            endpoint_id: None,
            secret: None,
            started_at: chrono::Utc::now(),
            last_synced_at: None,
            last_error: None,
        };
        if !self.repo.reserve(&connection).await? {
            return Err(SyncError::Conflict);
        }
        // Old deliveries stop being accepted once the new connection ID is saved.
        if let Some(old) = &old
            && let Err(error) = self.granola.unregister(old).await
        {
            tracing::warn!(error = ?error, "could not remove old Granola endpoint");
        }
        let url = format!(
            "{}/integrations/granola/webhooks/{}",
            self.public_url.trim_end_matches('/'),
            connection.id
        );
        let mut registered = None;
        for scope in SCOPE_PREFERENCE {
            match self.granola.register(&connection, &url, scope).await {
                Ok(Registration::Registered(webhook)) => {
                    registered = Some((webhook, scope));
                    break;
                }
                Ok(Registration::ScopeRejected) => continue,
                Err(error) => {
                    self.repo.failed_setup(connection.id).await?;
                    return Err(SyncError::Internal(error));
                }
            }
        }
        let Some((webhook, scope)) = registered else {
            self.repo.failed_setup(connection.id).await?;
            return Err(SyncError::Internal(rootcause::report!(
                "Granola rejected every webhook scope for this key"
            )));
        };
        // If a disconnect or another instance raced registration, retire the endpoint.
        let cleanup = Connection {
            endpoint_id: Some(webhook.id.clone()),
            ..connection.clone()
        };
        if !self.repo.activate(connection.id, webhook, scope).await? {
            self.granola.unregister(&cleanup).await?;
            return Err(SyncError::Conflict);
        }
        tracing::Span::current().record("scope", scope.as_ref());
        tracing::info!("Granola meeting sync started");
        Ok(())
    }

    /// Process one listing page. Each note keeps its own failure count,
    /// and notes beyond the page budget remain eligible for the next claim.
    async fn backfill_page(
        &self,
        job: &BackfillJob,
        error_recorded: &mut bool,
    ) -> Result<BackfillStep> {
        match self
            .backfill_rollout
            .enabled(&job.connection.user_id)
            .instrument(tracing::info_span!("granola.backfill_flag"))
            .await
        {
            Ok(true) => {}
            Ok(false) => return Ok(BackfillStep::Deferred),
            Err(_) => {
                tracing::warn!("could not read the Granola backfill rollout; deferring");
                return Ok(BackfillStep::Deferred);
            }
        }
        if !self.is_current(&job.connection).await? {
            return Ok(BackfillStep::Retry);
        }
        let span = tracing::Span::current();
        let deadline = tokio::time::Instant::now() + BACKFILL_PAGE_BUDGET;
        let listed = tokio::time::timeout(
            BACKFILL_LIST_BUDGET,
            self.granola.notes(&job.connection, job.cursor.as_deref()),
        )
        .instrument(tracing::info_span!("granola.backfill_list"))
        .await;
        let page = match listed {
            Err(_) => {
                record_page_error(&span, error_recorded);
                return Ok(listing_failure_step(job, false));
            }
            Ok(Ok(page)) => page,
            Ok(Err(error)) => {
                if let Some(wait) = throttle_wait(&error) {
                    return Ok(BackfillStep::Throttled(wait));
                }
                let invalid_cursor = matches!(
                    error.downcast_current_context::<ProviderError>(),
                    Some(ProviderError::InvalidCursor)
                );
                record_page_error(&span, error_recorded);
                tracing::warn!(error = ?error, "Granola backfill could not list notes");
                return Ok(listing_failure_step(job, invalid_cursor));
            }
        };
        if let Some(next) = &page.next {
            let reason = if job.cursor.as_ref() == Some(next)
                || job.seen_cursors.contains(&cursor_hash(next))
            {
                Some(GiveUpReason::RepeatedCursor)
            } else if job.seen_cursors.len() >= BACKFILL_TRAVERSAL_LIMIT {
                Some(GiveUpReason::TraversalLimit)
            } else {
                None
            };
            if let Some(reason) = reason {
                record_page_error(&span, error_recorded);
                tracing::warn!(?reason, "Granola backfill traversal stopped");
                return Ok(BackfillStep::GaveUp(reason));
            }
        }
        span.record("listed", page.notes.len());
        span.record("has_more", page.next.is_some());

        let mut remaining = false;
        let mut failures = job.note_failures.clone();
        // A moving listing may replace items between attempts. Keep at most
        // the IDs the current response can return.
        failures.retain(|id, _| page.notes.iter().any(|note| note.id.as_ref() == id));
        let mut throttled = None;
        let (mut deleted, mut already, mut missing, mut imported, mut failed) =
            (0_usize, 0_usize, 0_usize, 0_usize, 0_usize);
        for note in &page.notes {
            if note.deleted {
                deleted += 1;
                continue;
            }
            let attempts = failures
                .get(note.id.as_ref())
                .map_or(0, |failure| failure.attempts);
            if job.handled.contains(&note.id) || attempts >= BACKFILL_PAGE_ATTEMPTS {
                already += 1;
                continue;
            }
            tokio::time::sleep(BACKFILL_NOTE_PACING).await;
            let note_deadline = tokio::time::Instant::now() + BACKFILL_NOTE_BUDGET;
            if note_deadline > deadline {
                remaining = true;
                span.record("out_of_time", true);
                break;
            }
            let fetched = tokio::time::timeout_at(
                note_deadline,
                self.granola.meeting(&job.connection, &note.id),
            )
            .instrument(
                tracing::info_span!("granola.backfill_fetch_note", note_id = %note.id.as_ref()),
            )
            .await;
            let reason = match fetched {
                Err(_) => SkipReason::OutOfTime,
                Ok(Err(error)) => {
                    if let Some(wait) = throttle_wait(&error) {
                        throttled = Some(wait);
                        break;
                    }
                    if matches!(
                        error.downcast_current_context::<ProviderError>(),
                        Some(ProviderError::CredentialChanged)
                    ) {
                        return Ok(BackfillStep::Retry);
                    }
                    SkipReason::FetchFailed
                }
                Ok(Ok(None)) => {
                    missing += 1;
                    self.repo.mark_backfilled(job, &note.id).await?;
                    continue;
                }
                Ok(Ok(Some(meeting))) => {
                    let ingested = tokio::time::timeout_at(
                        note_deadline,
                        self.ingest_backfill(job, meeting)
                            .instrument(tracing::info_span!(
                                "granola.backfill_ingest_note", note_id = %note.id.as_ref(),
                                call_id = tracing::field::Empty
                            )),
                    )
                    .await;
                    match ingested {
                        Ok(Ok(())) => {
                            imported += 1;
                            self.repo.mark_backfilled(job, &note.id).await?;
                            continue;
                        }
                        Ok(Err(error))
                            if error
                                .downcast_current_context::<LostBackfillLease>()
                                .is_some() =>
                        {
                            return Err(error);
                        }
                        Ok(Err(_)) => SkipReason::ImportFailed,
                        Err(_) => SkipReason::OutOfTime,
                    }
                }
            };
            failed += 1;
            record_page_error(&span, error_recorded);
            let failure = NoteFailure {
                attempts: attempts + 1,
                reason,
            };
            remaining |= failure.attempts < BACKFILL_PAGE_ATTEMPTS;
            failures.insert(note.id.0.clone(), failure);
            self.repo.save_backfill_failures(job, &failures).await?;
        }
        span.record("deleted", deleted);
        span.record("already_handled", already);
        span.record("missing", missing);
        span.record("imported", imported);
        span.record("failed", failed);
        if let Some(wait) = throttled {
            return Ok(BackfillStep::Throttled(wait));
        }
        if remaining {
            return Ok(BackfillStep::Retry);
        }
        let skipped: Vec<_> = failures
            .into_iter()
            .filter(|(_, failure)| failure.attempts >= BACKFILL_PAGE_ATTEMPTS)
            .map(|(id, failure)| SkippedNote {
                note_id: NoteId(id),
                reason: failure.reason,
            })
            .collect();
        span.record("skipped", skipped.len());
        Ok(match page.next {
            Some(cursor) => BackfillStep::Next { cursor, skipped },
            None => BackfillStep::Done { skipped },
        })
    }

    async fn ingest_backfill(
        &self,
        job: &BackfillJob,
        meeting: call_core::imports::ImportedCall,
    ) -> Result<()> {
        // The adapter verified the fetch credential. Recheck the generation
        // and lease as the last await before the independently committed import.
        if !self.repo.admits_backfill(job).await? {
            return Err(rootcause::report!(LostBackfillLease).into());
        }
        let call_id = self.calls.ingest(meeting).await?;
        tracing::Span::current().record("call_id", tracing::field::display(call_id));
        Ok(())
    }

    async fn stop(&self, id: Uuid) -> Result<()> {
        let Some(connection) = self.repo.by_id(id).await? else {
            return Ok(());
        };
        self.repo.stop(connection.id).await?;
        // A removed connection can no longer authenticate this call; the
        // endpoint then fails deliveries until Granola disables it.
        if let Err(error) = self.granola.unregister(&connection).await {
            tracing::warn!(error = ?error, "could not remove disabled Granola endpoint");
        }
        Ok(())
    }
}

#[async_trait]
impl<R: SyncRepository, G: Granola, A: Accounts, V: DeliveryVerifier> SyncService
    for Service<R, G, A, V>
{
    async fn receive(
        &self,
        id: Uuid,
        delivery: Delivery<'_>,
    ) -> std::result::Result<(), SyncError> {
        let connection = self
            .repo
            .by_id(id)
            .await?
            .ok_or(SyncError::InvalidDelivery)?;
        // Granola discards 401 deliveries permanently; setup races must retry.
        let secret = connection.secret.as_ref().ok_or_else(|| {
            if connection.last_error.is_none() {
                SyncError::Unavailable
            } else {
                SyncError::InvalidDelivery
            }
        })?;
        if !self.verifier.verify(secret, &delivery) {
            return Err(SyncError::InvalidDelivery);
        }
        let event: Event =
            serde_json::from_slice(delivery.body).map_err(|_| SyncError::InvalidDelivery)?;
        if event.event_id.to_string() != delivery.id {
            return Err(SyncError::InvalidDelivery);
        }
        if self.is_current(&connection).await? {
            self.repo.enqueue(id, event).await?;
        }
        Ok(())
    }

    async fn tick(&self) -> Result<bool> {
        let Some(job) = self.repo.claim().await? else {
            return Ok(false);
        };
        let span = tracing::info_span!(
            "granola.sync_meeting",
            connection_id = %job.connection.id,
            event_id = %job.event.event_id,
            event_type = job.event.event_type.as_ref(),
            attempts = job.attempts,
            imported = tracing::field::Empty,
        );
        let result = async {
            if !self.is_current(&job.connection).await? {
                return Ok(());
            }
            let Some(meeting) = self
                .granola
                .meeting(&job.connection, &job.event.note_id)
                .await?
            else {
                return Ok(());
            };
            let current = self.repo.by_id(job.connection.id).await?;
            if let Some(current) = current
                && self.is_current(&current).await?
            {
                let call_id = self.calls.ingest(meeting).await?;
                tracing::Span::current().record("imported", tracing::field::display(call_id));
            }
            Ok::<(), rootcause::Report>(())
        }
        .instrument(span)
        .await;
        let outcome = event_outcome(&job, &result);
        self.repo.finish(&job, outcome).await?;
        if let Err(error) = result {
            if outcome == EventOutcome::GaveUp {
                tracing::error!(error = ?error, event_id = %job.event.event_id, attempts = job.attempts, "Granola meeting sync gave up on the event");
            } else {
                tracing::warn!(error = ?error, event_id = %job.event.event_id, "Granola meeting sync will retry");
            }
        }
        Ok(true)
    }

    #[tracing::instrument(
        name = "granola.reconcile",
        skip(self),
        fields(stopped, started),
        err(Debug)
    )]
    async fn reconcile(&self) -> Result<()> {
        // Granola only delivers to public HTTPS endpoints.
        if !self.public_url.starts_with("https://") {
            return Ok(());
        }
        let holders = self.accounts.holders().await?;
        let states = self.repo.states().await?;
        let plan = plan(&holders, &states, chrono::Utc::now());
        let span = tracing::Span::current();
        span.record("stopped", plan.stop.len().min(RECONCILE_BATCH));
        span.record("started", plan.start.len().min(RECONCILE_BATCH));
        for id in plan.stop.into_iter().take(RECONCILE_BATCH) {
            self.stop(id).await?;
        }
        for user in plan.start.into_iter().take(RECONCILE_BATCH) {
            match self.start(user).await {
                // Another instance is setting this user up.
                Ok(()) | Err(SyncError::Conflict) => {}
                Err(error) => {
                    tracing::warn!(error = %error, "Granola meeting sync setup failed; will retry")
                }
            }
        }
        Ok(())
    }

    #[tracing::instrument(name = "granola.restart_sync", skip_all, err(Debug))]
    async fn connected(&self, user: MacroUserIdStr<'static>) -> Result<()> {
        // Granola only delivers to public HTTPS endpoints.
        if !self.public_url.starts_with("https://") {
            return Ok(());
        }
        match self.start(user).await {
            // Another instance is setting this user up on the same
            // connection.
            Ok(()) | Err(SyncError::Conflict) => Ok(()),
            Err(error) => Err(rootcause::report!("{error}")),
        }
    }

    async fn backfill(&self) -> Result<bool> {
        let span = tracing::info_span!(
            "granola.backfill_page",
            connection_id = tracing::field::Empty,
            first_page = tracing::field::Empty,
            attempts = tracing::field::Empty,
            listed = tracing::field::Empty,
            deleted = tracing::field::Empty,
            missing = tracing::field::Empty,
            imported = tracing::field::Empty,
            failed = tracing::field::Empty,
            has_more = tracing::field::Empty,
            out_of_time = tracing::field::Empty,
            already_handled = tracing::field::Empty,
            skipped = tracing::field::Empty,
            step = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
        );
        let mut error_recorded = false;
        let result = async {
            let Some(job) = self
                .repo
                .claim_backfill()
                .instrument(tracing::info_span!("granola.backfill_claim"))
                .await?
            else {
                return Ok(false);
            };
            span.record("connection_id", tracing::field::display(job.connection.id));
            span.record("first_page", job.cursor.is_none());
            span.record("attempts", job.attempts);
            let step = match self.backfill_page(&job, &mut error_recorded).await {
                Ok(step) => step,
                Err(error)
                    if error
                        .downcast_current_context::<LostBackfillLease>()
                        .is_some() =>
                {
                    return Err(error);
                }
                Err(_) => {
                    record_page_error(&span, &mut error_recorded);
                    tracing::warn!("Granola backfill page will retry");
                    BackfillStep::Retry
                }
            };
            let outcome = match &step {
                BackfillStep::Next { .. } => "next",
                BackfillStep::Done { .. } => "done",
                BackfillStep::GaveUp(_) => "gave_up",
                BackfillStep::RestartListing => "restart_listing",
                BackfillStep::Retry => "retry",
                BackfillStep::RetryListing => "retry_listing",
                BackfillStep::Throttled(_) => "throttled",
                BackfillStep::Deferred => "deferred",
            };
            span.record("step", outcome);
            self.repo
                .finish_backfill(&job, step)
                .instrument(tracing::info_span!("granola.backfill_finish"))
                .await?;
            Ok(true)
        }
        .instrument(span.clone())
        .await;
        if result.is_err() {
            record_page_error(&span, &mut error_recorded);
        }
        result
    }
}

#[cfg(test)]
mod test;
