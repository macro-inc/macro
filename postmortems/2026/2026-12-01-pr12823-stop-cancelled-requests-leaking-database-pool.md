---
pr: 12823
title: "fix(email): stop cancelled requests leaking database pool connections"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - "Cargo.lock"
  - "crates/email/Cargo.toml"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/lock_timeouts.rs"
  - "crates/email/src/outbound/mailbox_pg/test/tls_front.rs"
  - "docs/development/rust.md"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/db_pool_usage.rs"
  - "services/email_service/src/lib.rs"
  - "services/email_service/src/server.rs"
  - "vendor/sqlx-postgres/README-MACRO.md"
  - "vendor/sqlx-postgres/src/connection/mod.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop cancelled requests leaking database pool connections

[#12823](https://github.com/macro-inc/macro/pull/12823), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The email API's database pools filled up one connection at a time until every route waited 30 s for a connection and failed. Each lost connection sat idle on the server after a `ROLLBACK` and was never handed out again.

The cause is in sqlx 0.8.6 with rustls. When a request is cancelled while its statement still runs, and that statement then fails, the pool's ping on release reads the error and closes the connection hard. `close_hard` shuts the stream down, which flushes it first, and over rustls a flush with nothing left to write waits for the server to send something. The server is idle and never sends anything. So the close never finishes, and the pool keeps counting that connection until the process exits.

The email API hits this through the Outlook webhook. While a mailbox's link row is locked, the webhook waits up to its 5 s `lock_timeout`, and a caller that hangs up first leaves the statement to fail unread. Every lost connection in production lines up, to the second, with a lock timeout on that statement whose request never answered. The requests that did answer (503 at 5 s) gave their connections back. Those lock timeouts became much more frequent with the last release, which is why pools only started running out now.

Upstream fixed the flush in `sqlx-core` (launchbadge/sqlx#4449, fixed by #4450, first released in 0.9.1).

## Fix

- `vendor/sqlx-postgres` (already our patched copy, for the cancelled-begin fix): `PgConnection::close_hard` drops the connection, closing the socket without any I/O. Upstream's fix changes the private `RustlsSocket::poll_flush` in `sqlx-core`, so copying it would mean vendoring a second crate. In 0.8.6 only the stream shutdown flushes with nothing to write, so this covers the same hang. Both patches go away with the move to sqlx 0.9.1, which `README-MACRO.md` already names as the point to drop this copy; the README and `docs/development/rust.md` now describe both.
- Two tests in `crates/email/src/outbound/mailbox_pg/test/lock_timeouts.rs` run over TLS. Test databases serve plain TCP, so a small in-process TLS front relays to them, using upstream's throwaway Ed25519 test certificate as DER bytes. The front sends each burst of the server's answers on as one TLS record, so the client reads a statement's last answers together, as it does in production. That is when the old close waits.
  - `a_hard_close_over_tls_does_not_wait_for_the_server` runs `SELECT 1` and then closes hard within 2 s.
  - `a_webhook_cancelled_during_its_lock_wait_gives_its_connection_back` runs the real webhook repository on a pool of one. It holds the link row lock as a CRM population does and hangs up on the webhook during its wait. It then checks that the pool hands out a new connection, on a different backend.
  - Both fail without the fix. Over plain TCP the close does not wait, which is why they need the front.
- email-service's API logs "database pool usage" once a minute, so a pool that is losing connections shows before requests start failing. The fields carry the names of document-storage-service's pool metrics (`db.client.connection.used`, `idle`, `max`). It runs on the existing background tracker, renamed from `flag_*` since it now covers both loops.
- A connection whose release ping fails is now closed at once: Postgres sees the client go away (and logs a reset) instead of keeping an idle connection open. Connections that release normally are unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
