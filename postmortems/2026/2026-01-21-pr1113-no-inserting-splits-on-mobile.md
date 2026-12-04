---
pr: 1113
title: "fix: no inserting splits on mobile"
date: 2026-01-21
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layout.ts"
severity: user-facing
source: enriched
---

# fix: no inserting splits on mobile

[#1113](https://github.com/macro-inc/macro/pull/1113), merged 2026-01-21.

## Symptom

Opening content through the split layout could insert another split on a narrow touch device.

## Root cause

`useSplitLayout` inserted a split without checking viewport width or input type.

## Fix

`layout.ts` calls `replaceSplit` when the mobile-width and touch-device checks both pass. The replacement receives the content and referral metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
