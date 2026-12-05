---
pr: 3310
title: "fix(channel): stop findbar previous from wrapping past most recent"
date: 2026-05-15
area: "channel"
crates: []
paths:
  - "js/app/packages/block-pdf/component/SimpleSearch.tsx"
  - "js/app/packages/channel/Channel/create-channel-find-bar.ts"
  - "js/app/packages/core/component/FindBar.tsx"
  - "js/app/packages/core/component/createFindBarController.ts"
severity: user-facing
source: enriched
---

# fix(channel): stop findbar previous from wrapping past most recent

[#3310](https://github.com/macro-inc/macro/pull/3310), merged 2026-05-15.

## Symptom

Choosing the previous match at the most recent channel find result could wrap to the
oldest loaded match while more results remained.

## Root cause

The shared find bar controller always wrapped at list boundaries.

## Fix

`js/app/packages/core/component/createFindBarController.ts` adds directional wrap
options and exposes whether each action can run. The channel disables previous wrapping
while another page remains, and `FindBar.tsx` uses the controller's state to disable the
corresponding button.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
