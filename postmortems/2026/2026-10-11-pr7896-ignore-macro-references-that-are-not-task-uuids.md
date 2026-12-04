---
pr: 7896
title: "fix(github): ignore MACRO- references that are not task UUIDs"
date: 2026-10-11
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/domain/models/sync.rs"
  - "crates/github/src/domain/models/test.rs"
severity: user-facing
source: backfilled
---

# fix(github): ignore MACRO- references that are not task UUIDs

[#7896](https://github.com/macro-inc/macro/pull/7896), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

`MacroTaskId::extract_from_text` (the legacy `MACRO-{short_uuid}` parser used for webhook task linking) treats any `macro-<base58>` word as a short UUID. `macro-inc` and `macro-3692` are valid base58, so they decode to tiny integers that are not UUIDs. `resolve_tasks` then calls `DocumentService::get_document` for each one. That fails with `NotFound`, which `#[tracing::instrument(err)]` logs at ERROR in both the service and the repository layer.

## Fix

Keep only extracted short UUIDs that decode to an RFC 4122 UUID (RFC variant with a known version). Real task ids are UUID v4/v7 and always pass. Org names and team task numbers never do. The `from_short_uuid` constructor is unchanged, because other crates use it.

Team references like `macro-3692` are still linked through `TeamTaskReference::extract_from_text`; a new test covers that.

## How it was found

_not recorded_

## Prevention

- `cargo test -p github` against a freshly migrated local Postgres (`SQLX_OFFLINE` unset): 304 passed, 0 failed. New tests:
  - `extract_keeps_uuid_v7_task_ids`
  - `extract_ignores_short_ids_that_are_not_uuids`
  - `extract_ignores_macro_inc_org_in_github_urls`
  - `extract_ignores_team_task_numbers`
  
  Existing extraction tests now use real short UUIDs instead of `abc123`-style strings.
- `just check`: OK.
- `cargo clippy -p github -- -D warnings -D clippy::disallowed_methods`: OK.

## Prior art

_not recorded_
