---
pr: 1825
title: "fix(email): Invalidate thread cache on scheduled send"
date: 2026-03-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/queries/email/thread.ts"
severity: user-facing
source: backfilled
---

# fix(email): Invalidate thread cache on scheduled send

[#1825](https://github.com/macro-inc/macro/pull/1825), merged 2026-03-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Invalidate thread message cache when scheduling a send, matching the pattern used by `useSendMessageMutation`
- Added optional `threadID` to `ScheduleMessageParams` and invalidate `emailKeys.threadMessages(threadID)` in the base mutation `onSuccess`
- **BaseInput.tsx (thread replies):** passes `currentThread?.db_id` as `threadID`
- **Compose.tsx (new messages):** passes `saveDraftMutation.data?.draft.thread_db_id` as `threadID` (available after draft save)
- Moved thread invalidation from BaseInput.tsx callback into the base mutation to keep it consistent across callers

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
