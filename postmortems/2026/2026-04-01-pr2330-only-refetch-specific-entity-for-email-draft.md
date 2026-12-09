---
pr: 2330
title: "fix: only refetch specific entity for email draft"
date: 2026-04-01
area: "repo"
crates: []
paths:
  - "js/app/packages/queries/email/draft.ts"
severity: user-facing
source: enriched
---

# fix: only refetch specific entity for email draft

[#2330](https://github.com/macro-inc/macro/pull/2330), merged 2026-04-01.

## Symptom

Saving an email draft invalidated all Soup results.

## Root cause

`useSaveDraftMutation` called `invalidateAllSoup` on success in `queries/email/draft.ts`.

## Fix

Use the saved draft's `thread_db_id` to refetch one `emailThread` entity. Skip the refetch when the response has no thread ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
