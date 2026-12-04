---
pr: 2398
title: "fix[sidebar]: focus bug"
date: 2026-04-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix[sidebar]: focus bug

[#2398](https://github.com/macro-inc/macro/pull/2398), merged 2026-04-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`SidebarLink` in `sidebar.tsx` adds a call to `layoutManager.returnFocus()`. The link handler uses the layout manager to restore focus when one is available.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
