---
pr: 2792
title: "fix(sidebar): remove icon color transition"
date: 2026-04-23
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): remove icon color transition

[#2792](https://github.com/macro-inc/macro/pull/2792), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In `sidebar.tsx`, simplify the `SidebarActionButton` icon wrapper classes. Remove the conditional accent color and the CSS color transition.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
