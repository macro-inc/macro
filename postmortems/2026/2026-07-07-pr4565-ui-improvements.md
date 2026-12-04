---
pr: 4565
title: "fix(inbox): ui improvements"
date: 2026-07-07
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/date-group-header.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/empty-states.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/group-by-date.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(inbox): ui improvements

[#4565](https://github.com/macro-inc/macro/pull/4565), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`group-by-date.ts` switches from calendar-week and month/year sections to relative date buckets, and `date-group-header.tsx` adds a collapsible header. `empty-states.tsx` gives Inbox a dedicated connect-email state, while `soup-view.tsx` uses shared preview visibility and hides the AI input in the new Inbox.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
