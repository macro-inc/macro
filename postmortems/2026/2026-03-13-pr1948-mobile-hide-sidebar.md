---
pr: 1948
title: "fix[mobile]: hide sidebar"
date: 2026-03-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: hide sidebar

[#1948](https://github.com/macro-inc/macro/pull/1948), merged 2026-03-13.

## Symptom

The app sidebar was rendered on mobile.

## Root cause

`Layout.tsx` gated the sidebar on authentication alone, and `AppSidebar` included mobile drawer and overlay behavior.

## Fix

`Layout.tsx` adds a mobile check before rendering the sidebar. `sidebar.tsx` revises the sidebar layout and removes the former outer mobile overlay wrapper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
