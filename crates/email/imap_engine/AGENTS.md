# imap_engine

## What it is

The IMAP/SMTP engine, a library that `email_service` and its `pubsub_workers`
run in process. `core` owns binding checks, credential promotion, message
identity, sync journals, draft versions and durable submission admission; the
typed inbound ports (`core/src/inbound_ports.rs`) are the only way in, so there is no
inbound layer. `outbound` owns Postgres, KMS and the pinned TLS mail transport.
Layers: core/outbound. Main's `core/src/` maps to `core/src/` (`inbound.rs`
is `inbound_ports.rs`), `outbound/src/` to `outbound/src/`; core's in-memory
fakes reach outbound tests via `test-utils`. The full invariants, budgets
and test fixtures are in the
[engine architecture](../../../docs/architecture/imap-engine.md#engine-invariants);
[provenance](PROVENANCE.md) records the port source.

## Boundaries

- Scope every operation by the link and both generations. Passwords stay KMS
  ciphertext outside one provider connection; no bearer access to mail servers.
- Keep the inbound ports typed: no JSON erasure, and the closed `Error` reaches
  the host unchanged. Ids are the `core/src/ids.rs` newtypes; read raw values only
  at the IMAP wire and PostgreSQL. `ToSchema` only on public API models.
- Hosts inject `ImapProviderHints`, the task tracker, shutdown token and drain.

## Checks

- `just rust-test -p 'imap_engine_*'` with `SQLX_OFFLINE`
  unset and a migrated database (SMTP tests use OpenSSL from the dev shell).
- Protocol and scale cases are `--ignored` and run against `docker/imap-lab`.

## Gotchas

- A persisted Unknown submission is never dispatched again. Commit it through
  `SubmissionFence` immediately before the DATA terminator, never earlier; after
  a 250 commit the acceptance alone first (`record_acceptance`).
- Commit `sent_copy_attempted` through `AppendGate` immediately before APPEND.
  Clear it only on a tagged NO/BAD or an APPEND with zero bytes written; after
  any other uncertain APPEND only search by exact Message-ID, never APPEND again.
- After shutdown an in-flight submission runs at most the host's drain: dropped
  before the fence it stays replayable, after it Unknown; a 250 save finishes.
- Resolve, block private addresses, pin the numeric socket, then validate the
  original TLS hostname. Local endpoint maps are local-environment only.
- Keep sync decisions in the pure `sync_core` and every pass bounded (window,
  folder, round and transfer budgets); UIDs only, checkpoint SELECT counters.
- Only Inbox is IDLE-watched; other folders rely on the STATUS poll and their
  full-scan timers. Fence role updates and server info to the current owner and both
  generations. Spare sockets belong to one link and both generations.
- RFC 7162 `MODIFIED` on STORE means Conflict even when the tagged status is OK.
