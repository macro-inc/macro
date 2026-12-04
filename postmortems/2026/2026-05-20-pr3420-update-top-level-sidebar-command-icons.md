---
pr: 3420
title: "fix(style): update top level sidebar command icons"
date: 2026-05-20
area: "style"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/icon/square-sidebar.svg"
  - "js/app/packages/icon/wide-command-k.svg"
severity: user-facing
source: enriched
---

# fix(style): update top level sidebar command icons

[#3420](https://github.com/macro-inc/macro/pull/3420), merged 2026-05-20.

## Symptom

The sidebar's Cmd+K icon was visually similar to the hotkey icon.

## Root cause

_not recorded_

## Fix

`app-sidebar/sidebar.tsx` uses a dedicated Cmd+K glyph. The sidebar toggle changes to a square icon and drops the hover animation state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
