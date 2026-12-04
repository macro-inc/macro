---
pr: 12396
title: "fix(desktop): keep the Companies header's Create and Search on screen in a narrow window"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/people-display-menu.tsx"
  - "apps/web/src/features/crm/components/record-visibility-filter.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(desktop): keep the Companies header's Create and Search on screen in a narrow window

[#12396](https://github.com/macro-inc/macro/pull/12396), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-48: Companies header cuts off Create CRM record and Search companies below ~520px

## Fix

The CRM list header never gave up any controls, so in a narrow window its actions row overflowed and hid Create and Search. It now uses `createLabelCollapse`, as the Email and Tasks headers do, to hide the view options, then Visibility's label, Visibility, the filters and finally the title until Create and Search fit, and brings each back once there is room.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-48/evidence/after-full-run.log`: the full native suite (`native:e2e`) passes, including "Companies header fits 520, 480, 440, 400, 360, 320px windows and restores its controls".
- **Checks:** `just check`, `bun run test -- src/features/crm src/components/view-shell src/lib/core/signal`, `bun run native:e2e:smoke`, `bun run native:e2e`. The header checker now also counts a control half hidden by the scrolling actions row as cut off; the Email, Tasks and Calendar checks still pass with it. The native fixture gained empty answers for the property catalog reads, without which smoke failed on main before reaching any header check.

## Prior art

_not recorded_
