---
pr: 13275
title: "fix(agents): settle the Agents section when the viewer has no team"
date: 2026-12-03
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/core/teammate-agents.test.ts"
  - "apps/web/src/features/agents-view/core/teammate-agents.ts"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): settle the Agents section when the viewer has no team

[#13275](https://github.com/macro-inc/macro/pull/13275), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-64: Agents sidebar 'Agents' section shows a loading skeleton forever when the user has no team or the team read fails

## Fix

With no team (or a failed team read) the agents read is disabled, and a disabled TanStack query with no data reports `pending`, which the section treated as loading forever. The section now derives its state from the team read first (`teammateListState`): no team settles and hides the section, a failed team read shows the load-failure line, and only a known team waits on the agents read.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-64/evidence/after-unit.log`: all 8 tests in `teammate-agents.test.ts` pass, including no-team, failed team read and kept-team-after-failed-refresh cases.
- **Checks:** `just check`, `bun run type-check` (apps/web), `bun run test src/features/agents-view` (32 files, 413 tests pass)

## Prior art

_not recorded_
