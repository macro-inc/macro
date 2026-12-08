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
source: enriched
---

# fix(email): give the list keyboard focus when it remounts

[#8236](https://github.com/macro-inc/macro/pull/8236), merged 2026-10-18.

## Symptom

Closing an email thread left keyboard focus on the page body. The remounted list's active descendant was no longer announced.

## Root cause

`EmailList` lacked a mount-time focus handoff when the thread view unmounted.

## Fix

Use `createSplitAutofocus` in `EmailList.tsx` to focus the grid on desktop when its panel is active and nothing else holds focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
