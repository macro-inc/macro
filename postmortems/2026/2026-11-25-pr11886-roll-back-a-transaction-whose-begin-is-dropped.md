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
source: enriched
---

# fix(db): roll back a transaction whose begin is dropped mid-flight

[#11886](https://github.com/macro-inc/macro/pull/11886), merged 2026-11-25.

## Symptom

Channels end-to-end runs could leave a pooled storage connection in an aborted transaction, causing later requests to fail until a restart.

## Root cause

SQLx PostgreSQL 0.8.6 only counted an open transaction after BEGIN returned. Cancellation while waiting could leave a server transaction open without triggering rollback before pool reuse.

## Fix

Patch the workspace to use vendored `sqlx-postgres` with the cancellation fix. Ensure an interrupted begin schedules cleanup before the same connection is reused.

## How it was found

Channel end-to-end failures and PostgreSQL transaction warnings showed later requests borrowing a connection with a stranded transaction.

## Prevention

Add cancellation cases in `crates/soup/src/outbound/pg_soup_repo/attention/test.rs` and `expanded/dynamic/test.rs`.

## Prior art

None found.
