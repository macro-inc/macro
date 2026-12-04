---
pr: 3030
title: "fix(sidebar): clicking on sidebar link appends to split history even if it's the same content"
date: 2026-05-04
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): clicking on sidebar link appends to split history even if it's the same content

[#3030](https://github.com/macro-inc/macro/pull/3030), merged 2026-05-04.

## Symptom

Clicking the sidebar link for the active view could add that view to split history again.

## Root cause

`SidebarLink` called `openWithSplit` with duplicate content allowed on every click.

## Fix

`sidebar.tsx` compares the active component ID with the link ID before opening a view. Shift-click still opens a new split and the Search link can focus the existing split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1834](https://github.com/macro-inc/macro/pull/1834): enabled intentional duplicate views from the sidebar.
