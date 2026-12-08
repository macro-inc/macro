---
pr: 5572
title: "Fix sidebar settings dropdown overflow with long user names"
date: 2026-08-11
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# Fix sidebar settings dropdown overflow with long user names

[#5572](https://github.com/macro-inc/macro/pull/5572), merged 2026-08-11.

## Symptom

A long name or email address stretched the sidebar settings menu beyond its intended width.

## Root cause

In `app-sidebar/sidebar.tsx`, the dropdown content had a minimum width without a maximum to constrain long labels.

## Fix

The dropdown sets viewport-aware minimum and maximum widths. Long header content can truncate within the menu.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
