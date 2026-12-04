---
pr: 4558
title: "fix(document): edit document project correctly removes old project from entity access"
date: 2026-07-07
area: "document"
crates: []
paths:
  - "rust/cloud-storage/documents/src/domain/service.rs"
  - "rust/cloud-storage/documents/src/domain/service/tests.rs"
severity: user-facing
source: enriched
---

# fix(document): edit document project correctly removes old project from entity access

[#4558](https://github.com/macro-inc/macro/pull/4558), merged 2026-07-07.

## Symptom

Moving a document could leave it associated with the old project.

## Root cause

The edit logic in `documents/src/domain/service.rs` called `add_entity_to_project` for the old project and entered that branch even when no move was requested.

## Fix

The service calls `remove_entity_from_project` only when a different project or an explicit clear was supplied. An omitted project ID leaves membership alone.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/documents/src/domain/service/tests.rs` adds coverage for the document project-edit behavior.

## Prior art

None found.
