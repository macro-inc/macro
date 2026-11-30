use super::{models::*, ports::*};
use async_trait::async_trait;
use call::domain::imports::CallImportService;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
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
/// Attempts at one backfill page before notes that still fail are skipped,
/// so one bad note cannot hold back the rest of the history.
pub(crate) const BACKFILL_PAGE_ATTEMPTS: i32 = 5;
/// Spacing between backfilled notes. A note costs at least two requests (the
/// note and its transcript), so this keeps backfill near four requests a
/// second, under Granola's sustained five.
const BACKFILL_NOTE_PACING: std::time::Duration = std::time::Duration::from_millis(500);
/// Time a backfill page may take, well inside the worker's 300 s timeout, so
/// a page always records its outcome and its attempt.
pub(crate) const BACKFILL_PAGE_BUDGET: std::time::Duration = std::time::Duration::from_secs(120);

fn listing_failure_step(job: &BackfillJob) -> BackfillStep {
    tracing::Span::current().record("otel.status_code", "ERROR");
    if job.cursor.is_some() && job.attempts >= BACKFILL_PAGE_ATTEMPTS {
        tracing::warn!("Granola's saved cursor kept failing; restarting the listing");
        BackfillStep::RestartListing
    } else {
        BackfillStep::Retry
    }
}

fn rate_limited(error: &rootcause::Report) -> bool {
    error.downcast_current_context::<RateLimited>().is_some()
}

/// How long a throttled page waits: Granola's `Retry-After` when it sent
/// one, otherwise a minute, never under a second or over an hour.
fn throttle_wait(error: &rootcause::Report) -> std::time::Duration {
    error
        .downcast_current_context::<RateLimited>()
        .and_then(|limited| limited.retry_after)
        .unwrap_or(std::time::Duration::from_secs(60))
        .clamp(
            std::time::Duration::from_secs(1),
            std::time::Duration::from_secs(3600),
        )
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

    /// Whether the job's connection still syncs; checked again before each
    /// import, as webhook deliveries are after their fetch.
    async fn still_current(&self, job: &BackfillJob) -> Result<bool> {
        match self.repo.by_id(job.connection.id).await? {
            Some(current) => self.is_current(&current).await,
            None => Ok(false),
        }
    }

    /// Import one listed page and decide where the backfill goes next.
    /// Notes are fetched with the same adapter and mapper as webhook
    /// deliveries, so both paths import a note identically. Each note is
    /// imported as soon as it is fetched. Page retries skip handled notes.
    /// If the listing restarts, the upsert on namespace and note ID keeps
    /// previously imported notes from duplicating.
    async fn backfill_page(&self, job: &BackfillJob) -> Result<BackfillStep> {
        match self.backfill_rollout.enabled(&job.connection.user_id).await {
            Ok(true) => {}
            Ok(false) => return Ok(BackfillStep::Deferred),
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the Granola backfill rollout; deferring");
                return Ok(BackfillStep::Deferred);
            }
        }
        if !self.is_current(&job.connection).await? {
            return Ok(BackfillStep::Retry);
        }
        let span = tracing::Span::current();
        let deadline = tokio::time::Instant::now() + BACKFILL_PAGE_BUDGET;
        let listed = tokio::time::timeout_at(
            deadline,
            self.granola.notes(&job.connection, job.cursor.as_deref()),
        )
        .await;
        let page = match listed {
            Err(_) => {
                span.record("out_of_time", true);
                return Ok(listing_failure_step(job));
            }
            Ok(Ok(page)) => page,
            Ok(Err(error)) if rate_limited(&error) => {
                return Ok(BackfillStep::Throttled(throttle_wait(&error)));
            }
            Ok(Err(error)) => {
                tracing::warn!(error = ?error, "Granola backfill could not list notes");
                return Ok(listing_failure_step(job));
            }
        };
        if page.next.is_some() && page.next == job.cursor {
            if job.attempts >= BACKFILL_PAGE_ATTEMPTS {
                span.record("otel.status_code", "ERROR");
                tracing::warn!("Granola kept repeating a listing cursor; giving up the backfill");
                return Ok(BackfillStep::GaveUp(GiveUpReason::RepeatedCursor));
            }
            return Err(rootcause::report!("Granola repeated a listing cursor"));
        }
        span.record("listed", page.notes.len());
        span.record("has_more", page.next.is_some());

        let (mut deleted, mut already, mut missing, mut imported) = (0_usize, 0_usize, 0, 0);
        let mut failures: Vec<SkippedNote> = Vec::new();
        let mut throttled = None;
        for (index, note) in page.notes.iter().enumerate() {
            if note.deleted {
                deleted += 1;
                continue;
            }
            if job.handled.contains(&note.id) {
                already += 1;
                continue;
            }
            tokio::time::sleep(BACKFILL_NOTE_PACING).await;
            let fetched = tokio::time::timeout_at(
                deadline,
                self.granola.meeting(&job.connection, &note.id),
            )
            .instrument(
                tracing::info_span!("granola.backfill_fetch_note", note_id = %note.id.as_ref()),
            )
            .await;
            let Ok(fetched) = fetched else {
                // Out of time: the notes not reached fail this attempt; the
                // next one resumes after the notes already handled.
                span.record("out_of_time", true);
                failures.extend(
                    page.notes[index..]
                        .iter()
                        .filter(|n| !n.deleted && !job.handled.contains(&n.id))
                        .map(|n| SkippedNote {
                            note_id: n.id.clone(),
                            reason: SkipReason::OutOfTime,
                        }),
                );
                break;
            };
            match fetched {
                Ok(Some(meeting)) => {
                    if !self.still_current(job).await? {
                        return Ok(BackfillStep::Retry);
                    }
                    match self
                        .calls
                        .ingest(meeting)
                        .instrument(tracing::info_span!("granola.backfill_ingest_note", note_id = %note.id.as_ref()))
                        .await
                    {
                        Ok(_) => {
                            imported += 1;
                            self.repo.mark_backfilled(job, &note.id).await?;
                        }
                        Err(error) => {
                            tracing::warn!(error = ?error, note_id = note.id.as_ref(), "could not import a backfilled Granola note");
                            failures.push(SkippedNote {
                                note_id: note.id.clone(),
                                reason: SkipReason::ImportFailed,
                            });
                        }
                    }
                }
                Ok(None) => {
                    missing += 1;
                    self.repo.mark_backfilled(job, &note.id).await?;
                }
                // Stop here; the page is retried once the allowance recovers.
                Err(error) if rate_limited(&error) => {
                    throttled = Some(throttle_wait(&error));
                    break;
                }
                Err(error) => {
                    tracing::warn!(error = ?error, note_id = note.id.as_ref(), "could not fetch a Granola note for backfill");
                    failures.push(SkippedNote {
                        note_id: note.id.clone(),
                        reason: SkipReason::FetchFailed,
                    });
                }
            }
        }
        span.record("deleted", deleted);
        span.record("already_handled", already);
        span.record("missing", missing);
        span.record("imported", imported);
        span.record("failed", failures.len());
        if !failures.is_empty() {
            span.record("otel.status_code", "ERROR");
        }

        if let Some(wait) = throttled {
            return Ok(BackfillStep::Throttled(wait));
        }
        if !failures.is_empty() && job.attempts < BACKFILL_PAGE_ATTEMPTS {
            return Ok(BackfillStep::Retry);
        }
        // The page moves on: what still failed after its last attempt is
        // given up on, recorded by note ID.
        span.record("skipped", failures.len());
        if !failures.is_empty() {
            let note_ids: Vec<&str> = failures.iter().map(|f| f.note_id.as_ref()).collect();
            tracing::warn!(
                ?note_ids,
                "skipping Granola notes after the page's last backfill attempt"
            );
        }
        Ok(match page.next {
            Some(cursor) => BackfillStep::Next {
                cursor,
                skipped: failures,
            },
            None => BackfillStep::Done { skipped: failures },
        })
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
        self.repo.finish(&job, result.is_ok()).await?;
        if let Err(error) = result {
            tracing::warn!(error = ?error, event_id = %job.event.event_id, "Granola meeting sync will retry");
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
        let Some(job) = self.repo.claim_backfill().await? else {
            return Ok(false);
        };
        let span = tracing::info_span!(
            "granola.backfill_page",
            connection_id = %job.connection.id,
            first_page = job.cursor.is_none(),
            attempts = job.attempts,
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
        let step = match self.backfill_page(&job).instrument(span.clone()).await {
            Ok(step) => step,
            Err(error) => {
                span.record("otel.status_code", "ERROR");
                tracing::warn!(parent: &span, error = ?error, "Granola backfill page will retry");
                BackfillStep::Retry
            }
        };
        let outcome = match &step {
            BackfillStep::Next { .. } => "next",
            BackfillStep::Done { .. } => "done",
            BackfillStep::GaveUp(_) => "gave_up",
            BackfillStep::RestartListing => "restart_listing",
            BackfillStep::Retry => "retry",
            BackfillStep::Throttled(_) => "throttled",
            BackfillStep::Deferred => "deferred",
        };
        span.record("step", outcome);
        self.repo
            .finish_backfill(&job, step)
            .instrument(span.clone())
            .await
            .inspect_err(|_| {
                span.record("otel.status_code", "ERROR");
            })?;
        Ok(true)
    }
}

#[cfg(test)]
mod test;
