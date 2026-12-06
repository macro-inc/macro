---
pr: 4726
title: "fix(pr): notifications not being marked as read on block open"
date: 2026-07-10
area: "pr"
crates: []
paths:
  - "js/app/packages/block-pr/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(pr): notifications not being marked as read on block open

[#4726](https://github.com/macro-inc/macro/pull/4726), merged 2026-07-10.

## Symptom

Opening a pull request block did not mark its notifications as read.

## Root cause

`PrBlockContent` had no read marker for the foreign entity ID.

## Fix

`js/app/packages/block-pr/component/Block.tsx` supplies the global notification source
to `DebouncedNotificationReadMarker`. The marker uses the open pull request's entity ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
