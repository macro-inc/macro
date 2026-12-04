---
pr: 2188
title: "fix(new-channels): properly handle deleted message updates"
date: 2026-03-25
area: "new-channels"
crates: []
paths:
  - "js/app/packages/queries/channel/sync.ts"
severity: user-facing
source: enriched
---

# fix(new-channels): properly handle deleted message updates

[#2188](https://github.com/macro-inc/macro/pull/2188), merged 2026-03-25.

## Symptom

Deleted channel messages could remain visible when the client processed a message update.

## Root cause

In `queries/channel/sync.ts`, `handleCommsMessage` treated update payloads as inserts without checking `deleted_at`.

## Fix

When `deleted_at` is present, resolve the target and remove it from its caches. For live updates, replace the cached state while preserving attachments, or insert the message if it is missing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
