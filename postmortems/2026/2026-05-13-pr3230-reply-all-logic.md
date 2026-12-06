---
pr: 3230
title: "fix(email): Reply all logic"
date: 2026-05-13
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BottomReplyButtons.tsx"
  - "js/app/packages/block-email/component/MessageActions.tsx"
  - "js/app/packages/block-email/util/recipientConversion.ts"
severity: user-facing
source: enriched
---

# fix(email): Reply all logic

[#3230](https://github.com/macro-inc/macro/pull/3230), merged 2026-05-13.

## Symptom

Reply All could appear in cases where it reached the same recipients as Reply, and the email top bar could offer only Reply All in cases where both actions were useful.

## Root cause

`MessageActions.tsx` counted recipients after filtering out the current user but did not use the sender exclusion or self-sent rule used to build replies. The bottom buttons had separate logic.

## Fix

`recipientConversion.ts` adds `isReplyAllEligible`, which excludes self-sent mail and checks for a recipient other than the sender and current user. `MessageActions.tsx` and `BottomReplyButtons.tsx` use that predicate and keep Reply available alongside eligible Reply All.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
