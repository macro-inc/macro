---
pr: 4836
title: "fix(soup): email send in preview panel opening entity in new split"
date: 2026-07-14
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
severity: user-facing
source: backfilled
---

# fix(soup): email send in preview panel opening entity in new split

[#4836](https://github.com/macro-inc/macro/pull/4836), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

It should just update the preview panel to show the next item instead. This also updates the logic for moving to the next entity after archive/mark done because sometimes it wouldn't go to the correct item

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
