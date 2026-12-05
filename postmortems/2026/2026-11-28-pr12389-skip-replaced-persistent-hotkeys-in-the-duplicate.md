---
pr: 12389
title: "fix(desktop): skip replaced persistent hotkeys in the duplicate-token warning"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/hotkeys.test.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(desktop): skip replaced persistent hotkeys in the duplicate-token warning

[#12389](https://github.com/macro-inc/macro/pull/12389), merged 2026-11-28.

## Symptom

Switching between Customers and Email logged duplicate movement hotkey warnings.

## Root cause

`hotkeys.ts` checked tokens before replacing persistent commands left on the split scope by the previous view.

## Fix

The duplicate check skips persistent commands the current override will replace. Conflicts with commands that are not being replaced still warn.

## How it was found

A desktop reproduction showed duplicate `entity.step` token warnings during the view switch.

## Prevention

`apps/web/src/lib/core/hotkey/hotkeys.test.ts` checks that replacing a persistent registration with different keys does not warn.

## Prior art

None found.
