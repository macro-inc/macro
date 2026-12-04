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
source: enriched
---

# fix(sidebar): hide the update prompt on mobile

[#9365](https://github.com/macro-inc/macro/pull/9365), merged 2026-11-02.

## Symptom

The desktop sidebar's automatic refresh prompt could open on phones and tablets.

## Root cause

In `sidebar-next/footer-actions.tsx`, the update button was mounted whenever an update existed, without a touch-device check.

## Fix

Gate the sidebar control on a non-touch layout. Its popover no longer mounts on touch devices, which retain their existing reload mechanisms.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
