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
source: enriched
---

# fix(tasks): ai created tasks get assigned team task id

[#4523](https://github.com/macro-inc/macro/pull/4523), merged 2026-07-06.

## Symptom

Tasks created through the AI document tool did not get a team task ID even when shared with the team.

## Root cause

`MarkdownSubtype::from_task_flag` always created task subtypes with no team ID. The tool did not provide the caller's team to the builder.

## Fix

`documents/src/inbound/toolset/create_document.rs` looks up the user's team for task creation. `documents/src/domain/create/mod.rs` passes the optional ID through `task_flag` to the subtype.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/documents/src/domain/create/mod.rs` updates the existing task subtype and builder tests to pass an explicit absent team ID.

## Prior art

- [#3483](https://github.com/macro-inc/macro/pull/3483): Earlier fix to task creation for users without a team.
