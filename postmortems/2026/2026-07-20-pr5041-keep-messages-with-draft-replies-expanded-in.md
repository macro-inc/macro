---
pr: 5041
title: "fix(email): keep messages with draft replies expanded in thread view"
date: 2026-07-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(email): keep messages with draft replies expanded in thread view

[#5041](https://github.com/macro-inc/macro/pull/5041), merged 2026-07-20.

## Symptom

On desktop, a draft reply could disappear from view after a newer email arrived in the thread.

## Root cause

`MessageList.tsx` used manual expansion, last-message status, and unread state without checking for an inline draft.

## Fix

`MessageList` adds a reactive draft lookup to the desktop expansion condition. This keeps the drafted-on message expanded after the newer message arrives.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
