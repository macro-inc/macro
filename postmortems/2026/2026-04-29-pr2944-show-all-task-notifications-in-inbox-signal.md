---
pr: 2944
title: "fix(soup): show all task notifications in inbox signal"
date: 2026-04-29
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/inbox-filters.ts"
severity: user-facing
source: enriched
---

# fix(soup): show all task notifications in inbox signal

[#2944](https://github.com/macro-inc/macro/pull/2944), merged 2026-04-29.

## Symptom

Task notifications were absent from Inbox signal for creators, mention recipients, or reply participants who were not assignees.

## Root cause

`inbox-filters.ts` applied an assignee gate after the server had already restricted results to the user's unfinished notifications.

## Fix

Remove the client-side assignment check. The task classification excludes closed tasks and lets eligible notification results from the inbox query through.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
