---
pr: 3484
title: "fix(tasks): share with team"
date: 2026-05-22
area: "tasks"
crates: []
paths:
  - "a.out"
  - "rust/cloud-storage/documents/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(tasks): share with team

[#3484](https://github.com/macro-inc/macro/pull/3484), merged 2026-05-22.

## Symptom

Creating a task with team sharing selected and no team ID returned a bad-request error.

## Root cause

The task creation path in `documents/src/domain/service.rs` required a team ID whenever `share_with_team` was true.

## Fix

The service runs the team-sharing branch only when sharing is requested and a team ID is present. A task can be created when there is no team to share it with.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
