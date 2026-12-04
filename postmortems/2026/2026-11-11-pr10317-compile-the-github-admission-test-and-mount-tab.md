---
pr: 10317
title: "fix(tests): compile the GitHub admission test and mount tab hotkeys"
date: 2026-11-11
area: "tests"
crates:
  - "scheduled_action"
  - "web"
paths:
  - "apps/web/src/components/app/tab-layout/tests/tab-hotkeys.test.tsx"
  - "crates/scheduled_action/src/domain/event_runs/admission/test.rs"
severity: user-facing
source: backfilled
---

# fix(tests): compile the GitHub admission test and mount tab hotkeys

[#10317](https://github.com/macro-inc/macro/pull/10317), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

main fails CI in two tests:
- The scheduled_action admission test builds an `IncomingEvent` without the `routine_id` field that #9991 added.
- The tab hotkeys test from #9632 mounts `DesktopTabsController` with a layout manager that has no `getOrchestrator`.

## Fix

- Set `routine_id: None` in the admission test.
- Give the hotkeys test's manager an orchestrator stub.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/tab-layout/tests/tab-hotkeys.test.tsx`

## Prior art

_not recorded_
