---
pr: 13085
title: "fix(toast): keep tablet notices above the floating bottom bar"
date: 2026-12-02
area: "toast"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Toast.docs.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
severity: user-facing
source: backfilled
---

# fix(toast): keep tablet notices above the floating bottom bar

[#13085](https://github.com/macro-inc/macro/pull/13085), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a tablet (touch at desktop width), notices use the desktop stack in the bottom-right corner, which ignored the floating bottom chrome. In Mail with the reading pane open, the "Marked as done" notice covered the thread's Up, Down and Done buttons until it went away. On touch, that stack now sits 12px above the floating chrome's measured height (`--mobile-content-inset-bottom`), as the phone stack already does, and never closer to the edge than its desktop 20px. Because that height includes the dock, tablet notices now sit above the dock on every view, and prompts and background-work notices in the same stack move up with them. Desktop is unchanged, and the Toast gallery's app-position preview follows the same rule.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
