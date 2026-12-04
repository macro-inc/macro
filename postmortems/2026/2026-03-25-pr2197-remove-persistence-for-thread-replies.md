---
pr: 2197
title: "fix(new-channels): remove persistence for thread-replies"
date: 2026-03-25
area: "new-channels"
crates: []
paths:
  - "js/app/packages/queries/client.ts"
  - "js/app/packages/queries/persistence-scopes.ts"
severity: user-facing
source: enriched
---

# fix(new-channels): remove persistence for thread-replies

[#2197](https://github.com/macro-inc/macro/pull/2197), merged 2026-03-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removed thread replies, attachments, and participants from the persisted channel query prefixes in `queries/persistence-scopes.ts`. Removed the old whole-cache database cleanup from `queries/client.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
