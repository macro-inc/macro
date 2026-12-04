---
pr: 2944
title: "fix(soup): show all task notifications in inbox signal"
date: 2026-04-29
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/inbox-filters.ts"
severity: user-facing
source: backfilled
---

# fix(soup): show all task notifications in inbox signal

[#2944](https://github.com/macro-inc/macro/pull/2944), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Inbox signal dropped task entities when the current user wasn't a task assignee, so notifications for task creators, mention recipients, and thread reply participants never surfaced. The inbox server query already gates on the user's not-done notifications (`documentDone: false`), so the client-side assignee gate was both redundant and wrong. `isSignalTask` now only excludes closed tasks.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
