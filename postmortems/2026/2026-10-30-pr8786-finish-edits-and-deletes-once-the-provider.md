---
pr: 8786
title: "fix(calendar): finish edits and deletes once the provider accepts them"
date: 2026-10-30
area: "calendar"
crates:
  - "email_api_client"
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: enriched
---

# fix(calendar): finish edits and deletes once the provider accepts them

[#8786](https://github.com/macro-inc/macro/pull/8786), merged 2026-10-30.

## Symptom

Outlook calendar save and delete could appear stuck for many seconds after the provider had accepted the change.

## Root cause

In `calendar/mutations.ts`, the awaited `onSettled` refresh kept the mutation pending while delta sync and viewport reads queued behind local cache work.

## Fix

Complete the mutation once the provider result settles and run refresh in the background. Skip an older refresh if a newer write has begun and add timing spans for the provider transport.

## How it was found

A development trace showed the provider write below one second while the next UI request lagged by roughly 29 seconds.

## Prevention

`calendar/tests/mutations.test.tsx` covers settling before the refresh and protecting a newer write from an older refetch.

## Prior art

None found.
