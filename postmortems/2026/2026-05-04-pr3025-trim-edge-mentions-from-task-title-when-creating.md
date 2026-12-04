---
pr: 3025
title: "fix(channel): trim edge @mentions from task title when creating from message"
date: 2026-05-04
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/core/util/taskExtraction.test.ts"
  - "js/app/packages/core/util/taskExtraction.ts"
severity: user-facing
source: backfilled
---

# fix(channel): trim edge @mentions from task title when creating from message

[#3025](https://github.com/macro-inc/macro/pull/3025), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When creating a task from a channel message, strip leading/trailing `@mention` tags from the generated title so it reads cleanly. Mentions in the middle remain as text and all mentioned users are still added as assignees.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/taskExtraction.test.ts`

## Prior art

_not recorded_
