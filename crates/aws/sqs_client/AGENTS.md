# sqs_client

A thin SQS client (`src/queue.rs`) plus one enqueue module and message shape per
downstream queue, each behind its own Cargo feature; consuming services own their
receive loops. Depends on no domain crate: ports implemented for `SQS` live with their
trait (such as `email`'s `sqs` feature), so this crate stays at the bottom of the
compile chain.

## Recipes

- New queue producer: `src/<area>.rs` → a feature in `Cargo.toml` → `pub mod <area>;`
  behind `#[cfg(feature = "<area>")]` in `src/lib.rs` → `default` if every consumer
  needs it.
- New field on a queue's message: the module's struct → its consuming service's
  deserialization (grep the queue name across `services/`).

## Checks

- `just rust-test -p sqs_client --no-default-features --features <area>` when changing one
  feature's gating.

## Gotchas

- A new message type reaches workers that may not decode it yet: producers and
  consumers deploy in parallel. Keep producing the old form until every consumer is
  rolled out, behind a deployment switch (see `gmail_label_write_batches` and its test
  against the released worker format).
- Email backfill messages and deferrals may carry W3C trace context
  (`src/email/trace_context.rs`); consumers adopt it before dispatching, and missing or
  malformed context never changes job behavior.
