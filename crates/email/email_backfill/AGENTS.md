# email_backfill

Email backfill jobs (`email_backfill_jobs`): a job's status and counters, the
initialization lease one worker holds while it lists an inbox, and the
completion-effects lease that runs a finished job's follow-ups once. The
email service's backfill worker drives it. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- The store reports what the row said (`InitLeaseAttempt`, `CompletionAttempt`);
  the core decides what that means (`InitLeaseClaim`, `BackfillCompletion`). Put
  a new outcome rule in `core/src/lease.rs`, not in SQL or a caller.
- `Error::Database` wraps the `sqlx::Error` transparently; callers that read a
  SQLSTATE convert it back into an `anyhow::Error` from the `sqlx::Error` itself
  (`email_service`'s `store_error`), or the SQLSTATE is lost from the chain.

## Checks

- `just rust-test -p email_backfill_core -p email_backfill_outbound`
