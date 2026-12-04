---
pr: 4523
title: "fix(tasks): ai created tasks get assigned team task id"
date: 2026-07-06
area: "tasks"
crates: []
paths:
  - "rust/cloud-storage/documents/src/domain/create/mod.rs"
  - "rust/cloud-storage/documents/src/inbound/toolset/create_document.rs"
severity: user-facing
source: backfilled
---

# fix(tasks): ai created tasks get assigned team task id

[#4523](https://github.com/macro-inc/macro/pull/4523), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

AI toolset `create_document` was not correctly generating a team_id for tasks despite forceably setting `share_with_team` to true. We now associate the task with the team if present.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
