---
pr: 1834
title: "fix(sidebar): allow opening duplicate views"
date: 2026-03-09
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): allow opening duplicate views

[#1834](https://github.com/macro-inc/macro/pull/1834), merged 2026-03-09.

## Symptom

Opening another instance of a sidebar view did not create a duplicate.

## Root cause

Split-opening calls in `AppSidebar` and `SidebarLink` omitted `allowDuplicate`.

## Fix

Pass `allowDuplicate: true` at the three sidebar call sites in `sidebar.tsx`. These actions can now open repeated instances of a view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
