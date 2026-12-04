---
pr: 8583
title: "fix(projects): keep inherited access when an edit does not move a folder"
date: 2026-10-23
area: "projects"
crates:
  - "projects"
paths:
  - "crates/projects/src/domain/service.rs"
  - "crates/projects/src/domain/service/tests.rs"
severity: user-facing
source: backfilled
---

# fix(projects): keep inherited access when an edit does not move a folder

[#8583](https://github.com/macro-inc/macro/pull/8583), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

`edit_project` always re-ran `move_project` against entity access, even when the edit left the parent alone (a rename, a team-share change). Re-running the move drops the access a nested folder and its contents inherit from the folders above, so sharing a nested folder silently removed inherited access.

Split out of #8367.

## Fix

- `crates/projects/src/domain/service.rs`: `edit_project` calls `move_project` only when the request sets a new parent.
- `crates/projects/src/domain/service/tests.rs`: regression test that sharing a nested project makes no entity-access move call.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/projects/src/domain/service/tests.rs`

## Prior art

_not recorded_
