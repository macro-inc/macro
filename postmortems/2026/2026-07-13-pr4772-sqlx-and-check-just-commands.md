---
pr: 4772
title: "fix(just): sqlx and check just commands"
date: 2026-07-13
area: "just"
crates: []
paths:
  - ".sqlx/query-00f5c74ee659c3676ea06b0fd5e3ad33905202426458176b9ba7ea8ac99fc3ee.json"
  - ".sqlx/query-8650979421df05be29af8d8b21c16cd01dbdbdbad7cce1333ee8b45d1f55cdfb.json"
  - ".sqlx/query-effa102b8b4009d40fb90ed8471199aae934ce6e23a5b8c5dc7d2cd0c4c8577a.json"
  - "tooling/just/rust.just"
  - "tooling/just/sqlx.just"
severity: user-facing
source: enriched
---

# fix(just): sqlx and check just commands

[#4772](https://github.com/macro-inc/macro/pull/4772), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

The workspace check in `tooling/just/rust.just` did not use the new package and feature selection, and the SQLx recipe included `sync_service` in workspace preparation.

## Fix

Run the workspace check with all features and exclude the two PDF test crates and `sync_service`. Check `sync_service` separately with the disallowed-methods lint, exclude it from SQLx preparation, and add three offline query records.

## How it was found

_not recorded_

## Prevention

`tooling/just/rust.just` now checks `sync_service` separately with `-Dclippy::disallowed_methods`.

## Prior art

None found.
