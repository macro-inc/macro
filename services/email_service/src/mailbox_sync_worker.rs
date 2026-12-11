//! Poll durable mailbox work. Notifications only change when that work is due.

use crate::util::redis::RedisClient;
use email_api_client_core::models::{EmailApiError, RateLimitOrigin};
use email_core::mailbox::telemetry::defer_reason;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use {
    email_core::mailbox::MailboxError, email_core::mailbox::MailboxGateway,
    email_core::mailbox::MailboxIngest, email_core::mailbox::MailboxSyncRepository,
    email_core::mailbox::MailboxSyncService,
};
use {
    email_core::mailbox::progress::MailboxProgressRepository,
    email_core::mailbox::progress::MailboxProgressService,
};

#[cfg(test)]
mod test;

/// How often each worker flushes its import counts and one worker logs the
/// Outlook health snapshot.
const HEALTH_INTERVAL: Duration = Duration::from_secs(60);

/// Domain services own sync and retry decisions; this loop only schedules work
/// and stops accepting work during shutdown. Interrupted work retains its lease.
///
/// A due folder page is claimed before every message read. An import keeps
/// its folders' next pages due, so a folder with new mail would otherwise wait
/// behind each worker's whole cycle of queued messages.
pub async fn run<R: MailboxSyncRepository, P: MailboxGateway, I: MailboxIngest>(
    service: MailboxSyncService<R, P, I>,
    cancellation: CancellationToken,
) {
    loop {
        let cycle = async {
            let mut worked = reported(service.discover_once().await);
            for _ in 0..32 {
                let enumerated = reported(service.enumerate_once().await);
                let reconciled = reported(service.reconcile_once().await);
                worked |= enumerated || reconciled;
                // With no message to read, the next cycle checks the folder
                // catalogs again instead of reading up to 32 more pages first.
                if !reconciled {
                    break;
                }
            }
            worked
        };
        let worked = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            worked = cycle => worked,
        };
        if !worked {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_secs(1)) => {},
            }
        }
    }
}

/// For units that log their own deferrals and failures with their mailbox.
fn reported(result: Result<bool, MailboxError>) -> bool {
    result.unwrap_or(false)
}

fn record(result: Result<bool, MailboxError>) -> bool {
    match result {
        Ok(worked) => worked,
        Err(MailboxError::Stale) => false,
        // The shared request gate pacing a mailbox is routine.
        Err(
            error @ MailboxError::Provider(EmailApiError::RateLimited {
                origin: RateLimitOrigin::Gate(_),
                ..
            }),
        ) => {
            tracing::debug!(defer_reason = defer_reason(&error), %error, "mailbox sync work deferred");
            false
        }
        Err(error) => {
            tracing::warn!(defer_reason = defer_reason(&error), %error, "mailbox sync work deferred");
            false
        }
    }
}

/// Every worker flushes the imports it counted each minute; whichever worker
/// claims the minute also logs one health snapshot per Outlook mailbox.
pub async fn run_health<R: MailboxProgressRepository>(
    service: MailboxProgressService<R>,
    redis: RedisClient,
    cancellation: CancellationToken,
) {
    let mut interval = tokio::time::interval(HEALTH_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => break,
            _ = interval.tick() => {},
        }
        let report = async {
            if let Err(error) = service.flush().await {
                tracing::warn!(%error, "failed to flush Outlook import counts");
            }
            // Slightly shorter than the interval so the next minute is free.
            if redis
                .claim_outlook_health_snapshot(HEALTH_INTERVAL - Duration::from_secs(5))
                .await
                && let Err(error) = service.report().await
            {
                tracing::warn!(%error, "failed to read the Outlook health snapshot");
            }
        };
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => break,
            () = report => {},
        }
    }
    // Keep the counts of the last minute.
    if let Err(error) = service.flush().await {
        tracing::warn!(%error, "failed to flush Outlook import counts");
    }
}

/// How often a lifecycle publisher looks for inbox removals that stalled.
const STALLED_REMOVAL_SWEEP: Duration = Duration::from_secs(10 * 60);

pub async fn run_lifecycle<R, E>(
    service: email_core::mailbox::lifecycle::InboxLifecycleService<R, E>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::lifecycle::InboxLifecycleRepository,
    E: email_core::mailbox::lifecycle::InboxLifecycleEffects,
{
    use futures::{StreamExt, stream};
    let mut next_sweep = tokio::time::Instant::now();
    // A restart safely revisits the first page; queued deletes prevent duplicates.
    let mut removal_cursor = None;
    loop {
        if tokio::time::Instant::now() >= next_sweep {
            next_sweep = tokio::time::Instant::now() + STALLED_REMOVAL_SWEEP;
            let result = tokio::select! {
                biased;
                _ = cancellation.cancelled() => return,
                result = service.resume_stalled_removals(removal_cursor) => result,
            };
            if let Ok(sweep) = result {
                removal_cursor = sweep.next;
            }
        }
        let cycle = async {
            let mut claims = stream::iter(0..4)
                .map(|_| service.publish_once())
                .buffer_unordered(4);
            let mut worked = false;
            while let Some(result) = claims.next().await {
                worked |= reported(result);
            }
            worked
        };
        let worked =
            tokio::select! {biased;_ = cancellation.cancelled()=>return,worked=cycle=>worked};
        if !worked {
            tokio::select! {biased;_ = cancellation.cancelled()=>return,_ = tokio::time::sleep(Duration::from_secs(1))=>{}}
        }
    }
}

pub async fn run_contacts<R, G, S>(
    service: email_core::mailbox::contacts::AddressBookService<R, G, S>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::contacts::AddressBookRepository,
    G: email_core::mailbox::contacts::AddressBookGateway,
    S: email_core::mailbox::contacts::ContactPhotoStorage,
{
    loop {
        let cycle = async {
            let mut worked = reported(service.sync_once().await);
            for _ in 0..8 {
                if !reported(service.photo_once().await) {
                    break;
                }
                worked = true;
            }
            worked
        };
        let worked = tokio::select! { biased; _ = cancellation.cancelled() => return, worked = cycle => worked };
        if !worked {
            tokio::select! { biased; _ = cancellation.cancelled() => return, _ = tokio::time::sleep(Duration::from_secs(5)) => {} }
        }
    }
}

/// How long shutdown waits for a claimed draft unit, inside the pubsub
/// worker's ECS stop timeout.
const DRAFT_DRAIN: Duration = crate::shutdown::UNIT_DRAIN;

/// Draft synchronization and sends run independently of bulk mailbox imports.
pub async fn run_drafts<R, G, M>(
    service: email_core::mailbox::drafts::MailboxDraftService<R, G, M>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::drafts::ports::DraftRepository,
    G: email_core::mailbox::drafts::ports::DraftGateway,
    M: email_core::mailbox::drafts::ports::DraftMaterializer,
{
    loop {
        if cancellation.is_cancelled() {
            return;
        }
        let unit = service.execute_once();
        tokio::pin!(unit);
        let worked = tokio::select! {
            biased;
            result = &mut unit => reported(result),
            _ = cancellation.cancelled() => {
                // A claimed draft may be mid-submission. Let it settle and
                // release its lease rather than leave it to lease expiry; an
                // interrupted IMAP submission is replayed by the next claim.
                if tokio::time::timeout(DRAFT_DRAIN, unit).await.is_err() {
                    tracing::warn!("draft work exceeded the shutdown drain; its lease will expire");
                }
                return;
            }
        };
        if !worked {
            tokio::select! { biased; _ = cancellation.cancelled() => return, _ = tokio::time::sleep(Duration::from_secs(1)) => {} }
        }
    }
}

/// Recover parked links independently of provider sync and startup catch-up.
pub async fn run_parked_work_recovery<R>(
    service: email_core::mailbox::parked_work_recovery::ParkedWorkRecoveryService<R>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::parked_work_recovery::ParkedWorkRecoveryRepository,
{
    loop {
        let result = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            result = service.tick(64) => result,
        };
        let progressing = match result {
            Ok(Some(page)) => !page.complete,
            Ok(None) => false,
            Err(error) => {
                tracing::warn!(?error, "parked mailbox work recovery page deferred");
                false
            }
        };
        if !progressing {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_secs(5)) => {},
            }
        }
    }
}

/// Run downstream projections independently so slow uploads do not hold sync pages.
pub async fn run_projections<R, E>(
    service: email_core::mailbox::projection::MailboxProjectionService<R, E>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::projection::MailboxProjectionRepository,
    E: email_core::mailbox::projection::MailboxProjectionEffects,
{
    use email_core::mailbox::projection::ProjectionTick;
    loop {
        let tick = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            result = service.project_once() => result,
        };
        let worked = reported(tick.map(|tick| match tick {
            ProjectionTick::Projected | ProjectionTick::Progress => true,
            ProjectionTick::Idle => false,
        }));
        if !worked {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_secs(1)) => {},
            }
        }
    }
}

/// Commands have their own scheduling loop so imports cannot starve user actions.
pub async fn run_commands<R, G>(
    service: email_core::mailbox::commands::MailboxCommandService<R, G>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::commands::MailboxCommandRepository,
    G: email_core::mailbox::commands::MailboxCommandGateway,
{
    loop {
        if cancellation.is_cancelled() {
            return;
        }
        let unit = service.execute_once();
        tokio::pin!(unit);
        let worked = tokio::select! {
            biased;
            result = &mut unit => reported(result),
            _ = cancellation.cancelled() => {
                // A claimed draft may be mid-submission. Let it settle and
                // release its lease rather than leave it to lease expiry; an
                // interrupted IMAP submission is replayed by the next claim.
                if tokio::time::timeout(DRAFT_DRAIN, unit).await.is_err() {
                    tracing::warn!("draft work exceeded the shutdown drain; its lease will expire");
                }
                return;
            }
        };
        if !worked {
            tokio::select! { biased; _ = cancellation.cancelled() => return, _ = tokio::time::sleep(Duration::from_secs(1)) => {} }
        }
    }
}

/// S3 deletions are safe to repeat; failed work retains its expiring claim.
pub async fn run_attachment_cleanup<R, S>(
    service: email_core::attachment_cleanup::DraftObjectCleanup<R, S>,
    cancellation: CancellationToken,
) where
    R: email_core::attachment_cleanup::DraftObjectCleanupRepository,
    S: email_core::attachment_cleanup::DraftObjectDeletion,
{
    loop {
        let result = tokio::select! {biased;_ = cancellation.cancelled()=>return,result=service.execute_once()=>result};
        let worked = match result {
            Ok(worked) => worked,
            Err(error) => {
                tracing::warn!(%error,"draft attachment cleanup deferred");
                false
            }
        };
        if !worked {
            tokio::select! {biased;_ = cancellation.cancelled()=>return,_ = tokio::time::sleep(Duration::from_secs(30))=>{}}
        }
    }
}

pub async fn run_settings<R, G>(
    service: email_core::mailbox::settings::MailboxSettingsService<R, G>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::settings::MailboxSettingsRepository,
    G: email_core::mailbox::settings::MailboxSettingsGateway,
{
    loop {
        let worked = tokio::select! {biased;_ = cancellation.cancelled()=>return,result=service.execute_once()=>reported(result)};
        if !worked {
            tokio::select! {biased;_ = cancellation.cancelled()=>return,_ = tokio::time::sleep(Duration::from_secs(1))=>{}}
        }
    }
}

pub async fn run_watches<R, G>(
    service: email_core::mailbox::watches::MailboxWatchService<R, G>,
    cancellation: CancellationToken,
) where
    R: email_core::mailbox::watches::MailboxWatchRepository,
    G: email_core::mailbox::watches::MailboxWatchGateway,
{
    loop {
        let worked = tokio::select! {biased;_ = cancellation.cancelled()=>return,result=service.execute_once()=>reported(result)};
        if !worked {
            tokio::select! {biased;_ = cancellation.cancelled()=>return,_ = tokio::time::sleep(Duration::from_secs(5))=>{}}
        }
    }
}

/// Resolve the retired delivery identity independently of destination saves.
pub async fn run_transfers<R, G>(
    service: email_core::draft_transfer::DraftRetirementService<R, G>,
    cancellation: CancellationToken,
) where
    R: email_core::draft_transfer::DraftTransferRepository,
    G: email_core::draft_transfer::DraftRetirementGateway,
{
    loop {
        let worked = tokio::select! {biased;_ = cancellation.cancelled()=>return,result=service.execute_once()=>record(result)};
        if !worked {
            tokio::select! {biased;_ = cancellation.cancelled()=>return,_ = tokio::time::sleep(Duration::from_secs(1))=>{}}
        }
    }
}

/// Each turn processes one catalog or one bounded reindex page. A cancelled
/// turn leaves its lease to expire; the database retains the last safe cursor.
pub async fn run_label_refresh<A, R, G, Q>(
    service: email_core::mailbox::label_rename::LabelRenameService<A, R, G, Q>,
    cancellation: CancellationToken,
) where
    A: email_core::mailbox::label_rename::LabelRenameAccess,
    R: email_core::mailbox::label_rename::LabelRenameRecords,
    G: email_core::mailbox::label_rename::LabelRenameGateway,
    Q: email_core::mailbox::inbox_sync::ThreadReindexQueue,
{
    loop {
        let worked = tokio::select! {biased; _ = cancellation.cancelled() => return,
        result = service.execute_once() => reported(result)};
        if !worked {
            tokio::select! {biased; _ = cancellation.cancelled() => return,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}}
        }
    }
}
