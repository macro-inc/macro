---
pr: 1378
title: "fix(email): Draft scroll bug"
date: 2026-02-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
severity: user-facing
source: enriched
---

# fix(email): Draft scroll bug

[#1378](https://github.com/macro-inc/macro/pull/1378), merged 2026-02-06.

## Symptom

The first email reply autosave jumped the thread to the bottom. Deleting a draft after a hard refresh also caused a jump.

## Root cause

The draft code in `BaseInput.tsx` refetched the active thread query. The query notification triggered Suspense, which detached and restored the message DOM and reset the scroll offset.

## Fix

Record the thread ID with `markThreadDraftSaved` during the draft operation. When the provider unmounts, remove the cached thread query in `EmailContext.tsx` so the next visit fetches fresh draft state.

## How it was found

The PR body records reproducing the jump on first autosave and on draft deletion after refreshing.

## Prevention

No new regression test added.

## Prior art

- [#770](https://github.com/macro-inc/macro/pull/770): It traced earlier email thread scroll jumps to mutation-driven query invalidation and Suspense.
