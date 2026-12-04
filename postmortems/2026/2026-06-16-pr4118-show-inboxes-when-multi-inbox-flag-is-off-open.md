---
pr: 4118
title: "fix(email): show inboxes when multi-inbox flag is off, open Email settings tab after add"
date: 2026-06-16
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/EmailAuth.tsx"
  - "js/app/packages/app/component/settings/Email.tsx"
severity: user-facing
source: backfilled
---

# fix(email): show inboxes when multi-inbox flag is off, open Email settings tab after add

[#4118](https://github.com/macro-inc/macro/pull/4118), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When the multi-inbox flag is off but inboxes already exist, Settings → Email now shows the full inbox list (remove still works, the primary still re-enables) and only hides Add inbox; the inbox selector, mobile filter drawer, and search facet already degraded this way. Also repoints the post-add redirect from the Account settings tab to the new Email settings tab.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
