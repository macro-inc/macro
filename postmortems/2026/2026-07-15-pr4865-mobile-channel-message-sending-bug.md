---
pr: 4865
title: "fix: mobile channel message sending bug"
date: 2026-07-15
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/SwipableRow.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
severity: user-facing
source: enriched
---

# fix: mobile channel message sending bug

[#4865](https://github.com/macro-inc/macro/pull/4865), merged 2026-07-15.

## Symptom

Sending a channel message on mobile could fail during cleanup.

## Root cause

A downstream cleanup accessed a prop narrowed by a Solid `Show` after the narrowed branch was torn down. `EmailContext.tsx` used the same pattern.

## Fix

Capture the row ID while the effect runs in `SwipableRow.tsx` and use it in cleanup. Capture the thread ID in the same way before removing a saved draft's thread cache.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
