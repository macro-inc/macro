---
pr: 8236
title: "fix(email): give the list keyboard focus when it remounts"
date: 2026-10-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
severity: user-facing
source: backfilled
---

# fix(email): give the list keyboard focus when it remounts

[#8236](https://github.com/macro-inc/macro/pull/8236), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Closing a thread remounts the list, but focus stayed on the page body. Keys still reached the list through the split's hotkey scope, but the grid's `aria-activedescendant` cursor wasn't announced, and anything that checks for a focused element treated the view as unfocused.

## Fix

The email list takes focus when it mounts with nothing focused on desktop (`createSplitAutofocus`), as thread views already do.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
