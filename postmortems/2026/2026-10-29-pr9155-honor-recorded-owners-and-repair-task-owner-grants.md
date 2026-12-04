---
pr: 9155
title: "fix(access-requests): honor recorded owners and repair task owner grants"
date: 2026-10-29
area: "access-requests"
crates:
  - "access_requests"
  - "macro_db_client"
paths:
  - "crates/access_requests/AGENTS.md"
  - "crates/access_requests/src/domain/service.rs"
  - "crates/access_requests/tests/workflow.rs"
  - "crates/macro_db_client/migrations/20261029215933_restore_task_owner_grants.sql"
severity: user-facing
source: backfilled
---

# fix(access-requests): honor recorded owners and repair task owner grants

[#9155](https://github.com/macro-inc/macro/pull/9155), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Document, chat, and folder reads decide "owner" from the recorded owner column (`DocumentAccessExtractor` and its chat and folder siblings return Owner before reading grants). Access-request state reads only `entity_access` grants. When the two disagree, the web app sees a permission change on every 30-second access poll and reloads the open document; #9118 papered over the one case we know about on the frontend.

The disagreement comes from a fixed bug that left bad data behind. Until #6343 (2026-09-11), `upsert_user_entity_access_bulk` put its `!= 'owner'` guard in the `ON CONFLICT` target, where it only steers index inference. Creating a task assigned to yourself ran that upsert as the assignee grant and rewrote the creator's own `owner` row to `edit`. On dev that left 538 documents (536 live, all tasks, 85 owners, created 2026-01-13 to 2026-09-11) whose creator's direct grant says `edit`; nothing after the fix is affected.

## Fix

- `access_requests`: `begin_request` reports `Owner` when the caller is the recorded user owner of a document, chat, or folder, matching those entities' read extractors. Other entity types read grants on both sides and are unchanged; bot-owned and team-owned entities are unchanged.
- Migration `20261029215933_restore_task_owner_grants`: raises each document owner's direct, non-folder `entity_access` row to `owner` where it is lower. It only updates existing rows (538 on dev, about 0.4 s for the selection) and sets `lock_timeout`.
- `crates/access_requests/AGENTS.md` records the recorded-owner rule.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/access_requests/tests/workflow.rs`

## Prior art

_not recorded_
