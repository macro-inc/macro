---
pr: 1915
title: "fix(sidebar): no draggable on links"
date: 2026-03-12
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): no draggable on links

[#1915](https://github.com/macro-inc/macro/pull/1915), merged 2026-03-12.

## Symptom

Sidebar links could start a native link drag.

## Root cause

The link in `app/component/app-sidebar/sidebar.tsx` left the browser's default draggable behavior enabled.

## Fix

The sidebar sets `draggable={false}` on the link. This disables native drag initiation on that element.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
