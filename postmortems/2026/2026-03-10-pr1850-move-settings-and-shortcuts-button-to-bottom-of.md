---
pr: 1850
title: "fix(sidebar): move settings and shortcuts button to bottom of sidebar"
date: 2026-03-10
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): move settings and shortcuts button to bottom of sidebar

[#1850](https://github.com/macro-inc/macro/pull/1850), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`AppSidebar` in `app-sidebar/sidebar.tsx` moves Settings and Shortcuts to its footer and puts Create in the previous Settings position. `Layout.tsx` drops its standalone `ShortcutsHelper`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
