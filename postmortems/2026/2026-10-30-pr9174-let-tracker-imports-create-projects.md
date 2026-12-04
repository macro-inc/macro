---
pr: 9174
title: "fix(import): let tracker imports create projects"
date: 2026-10-30
area: "import"
crates:
  - "ai_tools"
  - "import"
paths:
  - "Cargo.lock"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/import_trackers.rs"
  - "crates/import/src/domain/service/tracker_workspace/test.rs"
  - "crates/import/src/domain/service/tracker_workspace/values.rs"
severity: user-facing
source: backfilled
---

# fix(import): let tracker imports create projects

[#9174](https://github.com/macro-inc/macro/pull/9174), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Linear and Jira workspace imports never created projects. Every epic or
project failed with "surface ids must be random UUIDs", titles longer than
Macro's limits failed with "name too long", and every child task then failed
because its parent had not imported. An import of a few hundred issues wrote
nothing.

Project descriptions are collab surfaces, which only accept random-version
(v4/v7) UUIDs since #7192. The tracker importer derives each target id with
`Uuid::new_v5` so a replay reuses the same id, and the surface rejected it.
The tests use a fake creator, so they never reached the surface check.

## Fix

- `tracker_workspace/values.rs`: `target_id` still derives stable bytes from
  the ledger row (itself a random v7), but stamps them as v4 so the surface
  accepts them. Replays keep reusing one id.
- `ai_tools/src/import_trackers.rs`: cap project names at
  `MAX_INITIATIVE_NAME_GRAPHEMES` (100) and task names at
  `MAX_DOCUMENT_NAME_GRAPHEMES` (200). The body still links to the source item.
- A test that target ids are stable and random-version.

Rows that already failed retry by planning the import again.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
