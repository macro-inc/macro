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
source: backfilled
---

# Fix sidebar settings dropdown overflow with long user names

[#5572](https://github.com/macro-inc/macro/pull/5572), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixed an issue where the sidebar settings dropdown menu would stretch beyond its intended width when displaying long user names or email addresses. The dropdown now properly constrains its maximum width and allows content to truncate instead of expanding.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
