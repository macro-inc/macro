---
pr: 4412
title: "fix(sidebar): improve unread channels, call ui, create dropdown"
date: 2026-06-30
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar-create-menu.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/constants/hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(sidebar): improve unread channels, call ui, create dropdown

[#4412](https://github.com/macro-inc/macro/pull/4412), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`channels-unread-widget.tsx` switches unread entries to `NavRow` and adds size observation. `sidebar-create-menu.tsx` adds the sidebar create dropdown, and global hotkeys use its shared command scope.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
