---
pr: 9365
title: "fix(sidebar): hide the update prompt on mobile"
date: 2026-11-02
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/footer-actions.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(sidebar): hide the update prompt on mobile

[#9365](https://github.com/macro-inc/macro/pull/9365), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

The sidebar update button can appear on mobile and automatically open a
refresh prompt intended for the desktop rail.

## Fix

- Mount the sidebar update button only on non-touch layouts, hiding both
  the button and its popover on phones and tablets.
- Preserve desktop updates, existing touch reload toasts, and native
  update behavior.
- Document the desktop-only sidebar prompt in the navigation guide.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
