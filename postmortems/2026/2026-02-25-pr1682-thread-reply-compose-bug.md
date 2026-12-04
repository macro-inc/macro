---
pr: 1682
title: "fix(email): Thread reply compose bug"
date: 2026-02-25
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): Thread reply compose bug

[#1682](https://github.com/macro-inc/macro/pull/1682), merged 2026-02-25.

## Symptom

Undoing an email reply could restore its draft into another thread's composer.

## Root cause

In `block-email/component/BaseInput.tsx`, the undo-reply snapshot was shared across thread views and had no thread ID check when restoring.

## Fix

Store the originating `threadId` with the snapshot and require a match against the current thread when reading its draft ID or restoring its contents. Record a snapshot only when both the draft and thread IDs are available.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
