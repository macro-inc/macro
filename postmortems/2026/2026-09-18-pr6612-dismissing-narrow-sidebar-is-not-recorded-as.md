---
pr: 6612
title: "fix(viewshell): dismissing narrow sidebar is not recorded as preference at wider view"
date: 2026-09-18
area: "viewshell"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(viewshell): dismissing narrow sidebar is not recorded as preference at wider view

[#6612](https://github.com/macro-inc/macro/pull/6612), merged 2026-09-18.

## Symptom

Dismissing a narrow inner sidebar did not persist as a desktop collapse preference.

## Root cause

`ViewShell` kept narrow overlay state separately from the persisted wide collapse preference.

## Fix

Use a writable memo for narrow sidebar state in `ViewShell.tsx` and derive the visible collapsed state from the current breakpoint. Keep the wide preference distinct so an explicit desktop collapse persists.

## How it was found

_not recorded_

## Prevention

`ViewShell.test.tsx` covers restoring automatic collapse while preserving an explicit desktop collapse.

## Prior art

None found.
