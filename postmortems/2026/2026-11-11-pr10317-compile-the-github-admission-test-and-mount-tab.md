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
source: enriched
---

# fix(tests): compile the GitHub admission test and mount tab hotkeys

[#10317](https://github.com/macro-inc/macro/pull/10317), merged 2026-11-11.

## Symptom

Main CI failed in the scheduled-action admission test and the desktop tab hotkeys test.

## Root cause

The Rust fixture lacked `IncomingEvent.routine_id`, and the mocked layout manager lacked the `getOrchestrator` method required by `DesktopTabsController`.

## Fix

Set `routine_id: None` in `event_runs/admission/test.rs`. Supply a `getOrchestrator` stub in `tab-hotkeys.test.tsx` so the controller mounts.

## How it was found

Main CI reported failures in both tests.

## Prevention

The two fixtures now match the production event and manager interfaces.

## Prior art

- [#9991](https://github.com/macro-inc/macro/pull/9991): Added the routine ID field.
- [#9632](https://github.com/macro-inc/macro/pull/9632): Added the tab hotkey test.
