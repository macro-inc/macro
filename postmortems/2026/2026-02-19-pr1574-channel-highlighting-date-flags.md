---
pr: 1574
title: "fix[channel]: highlighting date flags"
date: 2026-02-19
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
severity: user-facing
source: enriched
---

# fix[channel]: highlighting date flags

[#1574](https://github.com/macro-inc/macro/pull/1574), merged 2026-02-19.

## Symptom

Channel date flags for new messages left the line above the date unhighlighted.

## Root cause

`MessageFlag` in `MessageContainer.tsx` hardcoded the upper line to the muted border style and only used `highlight` on the lower segments and label.

## Fix

Split the flag into `highlightAbove` and `highlightBelow` controls. A new message's date flag enables both controls and the `New` marker enables only the lower one.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
