---
pr: 4069
title: "fix(references): go to target message on reference click in one click"
date: 2026-06-15
area: "references"
crates: []
paths:
  - "js/app/packages/core/component/References.tsx"
severity: user-facing
source: backfilled
---

# fix(references): go to target message on reference click in one click

[#4069](https://github.com/macro-inc/macro/pull/4069), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a channel-message reference in a document's side panel required two clicks — the first opened the channel at the bottom, the second scrolled to the target message. It now lands on the target message in a single click by reusing the `navigateToChannelMessage` helper (the same approach as PR #3897), which passes the message params into `openWithSplit` and then awaits `goToLocationFromParams`, instead of opening the channel without params and racing a separate scroll call.

Closes MACRO-1827.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
