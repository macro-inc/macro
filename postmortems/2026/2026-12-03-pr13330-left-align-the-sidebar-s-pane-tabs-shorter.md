---
pr: 13330
title: "fix(teammates): left-align the sidebar's pane tabs, shorter creator hero line"
date: 2026-12-03
area: "teammates"
crates:
  - "web"
paths:
  - "apps/web/src/features/teammate-sidebar/views/shared/teammate-sidebar-body.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-creator.ts"
severity: user-facing
source: backfilled
---

# fix(teammates): left-align the sidebar's pane tabs, shorter creator hero line

[#13330](https://github.com/macro-inc/macro/pull/13330), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The teammate sidebar's pane tabs (Tasks, Computer, Costs, Mail, Access) were centered under a left-aligned panel, and the agent creator's hero line was long.

## Fix

- The pane tabs start at the left edge (`justify-start`).
- The creator's description (`agentCreator.description`) reads "A Macro Bot of your own that can navigate your workspace". Other languages pick it up in the next translation pass.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
