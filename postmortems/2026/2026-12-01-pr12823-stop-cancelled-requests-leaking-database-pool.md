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
source: enriched
---

# fix(email): stop cancelled requests leaking database pool connections

[#12823](https://github.com/macro-inc/macro/pull/12823), merged 2026-12-01.

## Symptom

Email API database pools could lose capacity until routes timed out acquiring a connection.

## Root cause

The SQLx PostgreSQL hard-close path performed I/O on a failed TLS connection. Shutdown could stall, keeping the connection counted in the pool.

## Fix

The vendored PostgreSQL adapter drops the connection in `PgConnection::close_hard` so closing does not wait on the stream. Pool capacity can be reclaimed after cancellation and release errors.

## How it was found

Pool failures coincided with server connections left idle after rollback.

## Prevention

`crates/email/src/outbound/mailbox_pg/test/lock_timeouts.rs` verifies that a cancelled webhook returns pool capacity, using the TLS fixture in `tls_front.rs`.

## Prior art

None found.
