---
pr: 1191
title: "fix[mobile]: send button issue"
date: 2026-01-26
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: send button issue

[#1191](https://github.com/macro-inc/macro/pull/1191), merged 2026-01-26.

## Symptom

_not recorded_

## Root cause

In `block-channel/component/BaseInput.tsx`, the send button waited for a click and left the pointer-down default behavior in place.

## Fix

The send button now handles `onPointerDown` and calls `preventDefault()` before sending. This runs the send action at the start of the pointer interaction.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
