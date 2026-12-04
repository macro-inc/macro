---
pr: 3051
title: "fix(sync): lower requirement for document initialization to edit"
date: 2026-05-04
area: "sync"
crates: []
paths:
  - "rust/sync-service/src/durable_object.rs"
severity: user-facing
source: enriched
---

# fix(sync): lower requirement for document initialization to edit

[#3051](https://github.com/macro-inc/macro/pull/3051), merged 2026-05-04.

## Symptom

A user with edit access could not initialize a document through sync.

## Root cause

`DocumentSyncSession` checked for `AccessLevel::Owner` at initialization.

## Fix

Check for `AccessLevel::Edit` in `rust/sync-service/src/durable_object.rs`. Editors now meet the initialization requirement.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
