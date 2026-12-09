---
pr: 3383
title: "fix(sidebar): stop focus from getting trapped in sidebar"
date: 2026-05-19
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): stop focus from getting trapped in sidebar

[#3383](https://github.com/macro-inc/macro/pull/3383), merged 2026-05-19.

## Symptom

After clicking a sidebar control, keyboard focus could stay in the sidebar.

## Root cause

`SidebarActionButton` and the expand toggle accepted the browser's default focus on mouse down. The toggle did not restore split focus after activation.

## Fix

Prevent default primary mouse-down behavior on both controls in `sidebar.tsx`. Call the split manager's `returnFocus` after toggling the sidebar.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
