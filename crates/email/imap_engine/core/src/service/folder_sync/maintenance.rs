//! Bounded index maintenance, run before folder work so a failing folder cannot
//! stop it: each round is one fenced transaction of at most `MAINTENANCE_BATCH`
//! rows per step, and a pass runs rounds until done or out of time.
use super::*;

/// Rounds one pass may run; the rest continues next pass.
const MAINTENANCE_ROUNDS: u32 = 8;

impl Engine {
    pub(super) async fn maintain(
        &self,
        account: &mut Account,
        now: DateTime<Utc>,
        deadline: tokio::time::Instant,
    ) -> Result<PassOutcome, Error> {
        let span = tracing::Span::current();
        let mut total = Maintenance::default();
        for _ in 0..MAINTENANCE_ROUNDS {
            let round = self
                .repository
                .maintain(
                    account,
                    now,
                    now - sync_core::VANISHED_WINDOW,
                    now - sync_core::MOVE_RESERVATION_TTL,
                    sync_core::MAINTENANCE_BATCH,
                )
                .await?;
            total.retired += round.retired;
            total.expired += round.expired;
            total.deleted_messages += round.deleted_messages;
            total.expired_reservations += round.expired_reservations;
            span.record("sync.retired", total.retired);
            span.record("sync.expired", total.expired);
            if !round.more(sync_core::MAINTENANCE_BATCH) {
                return Ok(PassOutcome::Complete);
            }
            if tokio::time::Instant::now() >= deadline {
                break;
            }
        }
        Ok(PassOutcome::Yielded)
    }
}
