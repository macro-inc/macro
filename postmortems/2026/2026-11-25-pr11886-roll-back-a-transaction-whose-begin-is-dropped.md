---
pr: 11886
title: "fix(db): roll back a transaction whose begin is dropped mid-flight"
date: 2026-11-25
area: "db"
crates:
  - "soup"
  - "workspace-hack"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/soup/src/outbound/pg_soup_repo/attention/test.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic/test.rs"
  - "crates/workspace-hack/Cargo.toml"
  - "docs/development/rust.md"
  - "nix/cloud-storage.nix"
  - "vendor/sqlx-postgres/Cargo.toml"
  - "vendor/sqlx-postgres/LICENSE-APACHE"
  - "vendor/sqlx-postgres/LICENSE-MIT"
  - "vendor/sqlx-postgres/README-MACRO.md"
  - "vendor/sqlx-postgres/src/advisory_lock.rs"
  - "vendor/sqlx-postgres/src/any.rs"
  - "vendor/sqlx-postgres/src/arguments.rs"
  - "vendor/sqlx-postgres/src/column.rs"
  - "vendor/sqlx-postgres/src/connection/describe.rs"
  - "vendor/sqlx-postgres/src/connection/establish.rs"
  - "vendor/sqlx-postgres/src/connection/executor.rs"
  - "vendor/sqlx-postgres/src/connection/mod.rs"
  - "vendor/sqlx-postgres/src/connection/sasl.rs"
  - "vendor/sqlx-postgres/src/connection/stream.rs"
  - "vendor/sqlx-postgres/src/connection/tls.rs"
  - "vendor/sqlx-postgres/src/copy.rs"
  - "vendor/sqlx-postgres/src/database.rs"
  - "vendor/sqlx-postgres/src/error.rs"
  - "vendor/sqlx-postgres/src/io/buf_mut.rs"
  - "vendor/sqlx-postgres/src/io/mod.rs"
  - "vendor/sqlx-postgres/src/lib.rs"
  - "vendor/sqlx-postgres/src/listener.rs"
  - "vendor/sqlx-postgres/src/message/authentication.rs"
  - "vendor/sqlx-postgres/src/message/backend_key_data.rs"
  - "vendor/sqlx-postgres/src/message/bind.rs"
  - "vendor/sqlx-postgres/src/message/close.rs"
  - "vendor/sqlx-postgres/src/message/command_complete.rs"
  - "vendor/sqlx-postgres/src/message/copy.rs"
  - "vendor/sqlx-postgres/src/message/data_row.rs"
  - "vendor/sqlx-postgres/src/message/describe.rs"
  - "vendor/sqlx-postgres/src/message/execute.rs"
  - "vendor/sqlx-postgres/src/message/flush.rs"
  - "vendor/sqlx-postgres/src/message/mod.rs"
  - "vendor/sqlx-postgres/src/message/notification.rs"
  - "vendor/sqlx-postgres/src/message/parameter_description.rs"
  - "vendor/sqlx-postgres/src/message/parameter_status.rs"
  - "vendor/sqlx-postgres/src/message/parse.rs"
  - "vendor/sqlx-postgres/src/message/parse_complete.rs"
  - "vendor/sqlx-postgres/src/message/password.rs"
  - "vendor/sqlx-postgres/src/message/query.rs"
  - "vendor/sqlx-postgres/src/message/ready_for_query.rs"
  - "vendor/sqlx-postgres/src/message/response.rs"
  - "vendor/sqlx-postgres/src/message/row_description.rs"
  - "vendor/sqlx-postgres/src/message/sasl.rs"
  - "vendor/sqlx-postgres/src/message/ssl_request.rs"
  - "vendor/sqlx-postgres/src/message/startup.rs"
  - "vendor/sqlx-postgres/src/message/sync.rs"
  - "vendor/sqlx-postgres/src/message/terminate.rs"
  - "vendor/sqlx-postgres/src/migrate.rs"
  - "vendor/sqlx-postgres/src/options/connect.rs"
  - "vendor/sqlx-postgres/src/options/doc.md"
  - "vendor/sqlx-postgres/src/options/mod.rs"
  - "vendor/sqlx-postgres/src/options/parse.rs"
  - "vendor/sqlx-postgres/src/options/pgpass.rs"
  - "vendor/sqlx-postgres/src/options/ssl_mode.rs"
  - "vendor/sqlx-postgres/src/query_result.rs"
  - "vendor/sqlx-postgres/src/row.rs"
  - "vendor/sqlx-postgres/src/statement.rs"
  - "vendor/sqlx-postgres/src/testing/mod.rs"
  - "vendor/sqlx-postgres/src/transaction.rs"
  - "vendor/sqlx-postgres/src/type_checking.rs"
  - "vendor/sqlx-postgres/src/type_info.rs"
  - "vendor/sqlx-postgres/src/types/array.rs"
  - "vendor/sqlx-postgres/src/types/bigdecimal-range.md"
  - "vendor/sqlx-postgres/src/types/bigdecimal.rs"
  - "vendor/sqlx-postgres/src/types/bit_vec.rs"
  - "vendor/sqlx-postgres/src/types/bool.rs"
  - "vendor/sqlx-postgres/src/types/bytes.rs"
  - "vendor/sqlx-postgres/src/types/chrono/date.rs"
  - "vendor/sqlx-postgres/src/types/chrono/datetime.rs"
  - "vendor/sqlx-postgres/src/types/chrono/mod.rs"
  - "vendor/sqlx-postgres/src/types/chrono/time.rs"
  - "vendor/sqlx-postgres/src/types/citext.rs"
  - "vendor/sqlx-postgres/src/types/cube.rs"
  - "vendor/sqlx-postgres/src/types/float.rs"
  - "vendor/sqlx-postgres/src/types/geometry/box.rs"
  - "vendor/sqlx-postgres/src/types/geometry/circle.rs"
  - "vendor/sqlx-postgres/src/types/geometry/line.rs"
  - "vendor/sqlx-postgres/src/types/geometry/line_segment.rs"
  - "vendor/sqlx-postgres/src/types/geometry/mod.rs"
  - "vendor/sqlx-postgres/src/types/geometry/path.rs"
  - "vendor/sqlx-postgres/src/types/geometry/point.rs"
  - "vendor/sqlx-postgres/src/types/geometry/polygon.rs"
  - "vendor/sqlx-postgres/src/types/hstore.rs"
  - "vendor/sqlx-postgres/src/types/int.rs"
  - "vendor/sqlx-postgres/src/types/interval.rs"
  - "vendor/sqlx-postgres/src/types/ipnet/ipaddr.rs"
  - "vendor/sqlx-postgres/src/types/ipnet/ipnet.rs"
  - "vendor/sqlx-postgres/src/types/ipnet/mod.rs"
  - "vendor/sqlx-postgres/src/types/ipnetwork/ipaddr.rs"
  - "vendor/sqlx-postgres/src/types/ipnetwork/ipnetwork.rs"
  - "vendor/sqlx-postgres/src/types/ipnetwork/mod.rs"
  - "vendor/sqlx-postgres/src/types/json.rs"
paths_total: 122
severity: user-facing
source: backfilled
---

# fix(db): roll back a transaction whose begin is dropped mid-flight

[#11886](https://github.com/macro-inc/macro/pull/11886), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Since 22 November the channels end-to-end suite on `main` has often ended with a document storage service connection stuck in an aborted transaction. Every request that gets that connection fails until the service restarts ("Conversation unavailable", "Couldn't load conversations").

The cause is in `sqlx-postgres` 0.8.6. `begin` counts a transaction only once the server answers its `BEGIN`. When a begin future is dropped before that answer (a request or a live subscription ends while it waits), the server is left inside a transaction and nothing rolls it back, because the rollback a dropped transaction queues is skipped while the count is zero. The pool then gives that connection to the next borrower:

- An ordinary statement runs inside the stale transaction. Postgres logs `there is already a transaction in progress`.
- Soup's snapshot `BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY` fails on it with `SET TRANSACTION ISOLATION LEVEL must be called before any query`. The connection is then aborted for good.

This affects every begin in the workspace (about 660 outside tests), not one call site. Upstream fixed it in launchbadge/sqlx#4394, released in 0.9.1. There is no 0.8 release with the fix.

Measured on the channels suite, six runs of each build dispatched together on the same base (`eee616fdea2`); the counts are the document storage service's `there is already a transaction in progress` notices, one per BEGIN that landed on a stranded connection:

| Build | Runs | Stranded connections | Runs with an aborted connection |
| --- | --- | --- | --- |
| `main` | 6 | 10 (1, 0, 3, 1, 2, 3) | 1 |
| This branch, plus a log line in the begin guard | 6 | 0 | 0 |

Both builds also carried a CI-only change that drops `mold` from the flags of the suite's wasm build, which `rust-lld` rejects on a wasm cache miss. With the same rate in both builds, the chance that all ten strands fall on `main`'s runs is 2^-10, about 0.001.

A diagnostic build of this branch logged every begin dropped before the server answered: 13 in those six runs, none of which stranded its connection. Nine were the channel list's read (`channels::domain::list_service::get_channels`, under the `ChannelListSoup`, `ChannelDetailSoup`, `ItemPreviews` and directory backfill queries), two Soup's snapshot read, one the contacts directory and one a notification batch. None was the work feed's read of known items.

## Fix

```
before:  queue BEGIN ── await answer ──▶ depth += 1
                         ▲ dropped here: depth 0, rollback skipped, server in a transaction
after:   queue BEGIN ── depth += 1 ── await answer ──▶ (not in a transaction? depth -= 1)
                                       ▲ dropped here: depth 1, ROLLBACK queued, pool drains it
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
