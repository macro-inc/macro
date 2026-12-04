---
pr: 11073
title: "fix(calendar): stop naming Google in the syncing banner"
date: 2026-11-17
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SyncStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SyncStatus.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): stop naming Google in the syncing banner

[#11073](https://github.com/macro-inc/macro/pull/11073), merged 2026-11-17.

## Symptom

The calendar sync banner named Google even for users importing an Outlook calendar.

## Root cause

`SyncStatus.tsx` hard-coded the provider in the first-import message.

## Fix

`SyncStatus.tsx` uses provider-neutral wording and explains that import may take a while. The calendar guide matches the new banner.

## How it was found

_not recorded_

## Prevention

`SyncStatus.test.tsx` checks the provider-neutral import notice.

## Prior art

None found.
