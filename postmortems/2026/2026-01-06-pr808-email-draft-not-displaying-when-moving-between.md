---
pr: 808
title: "fix(email): Email draft not displaying when moving between soup and email"
date: 2026-01-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): Email draft not displaying when moving between soup and email

[#808](https://github.com/macro-inc/macro/pull/808), merged 2026-01-06.

## Symptom

Reopening an email thread could show old draft state after a draft was saved or deleted.

## Root cause

`BaseInput` changed drafts without refreshing the query that supplied the thread's
messages.

## Fix

`js/app/packages/block-email/component/BaseInput.tsx` adds `refetchThreadMessages`,
which calls `ctx.query.refetch()`. Draft-changing paths invoke it so the thread query
reflects saved and deleted drafts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#566](https://github.com/macro-inc/macro/pull/566): Also fixes email draft handling in the shared input.
