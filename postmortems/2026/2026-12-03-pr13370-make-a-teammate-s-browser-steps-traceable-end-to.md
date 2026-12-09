---
pr: 13370
title: "fix(teammate): make a teammate's browser steps traceable end to end"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - ".agents/skills/agent-session-analysis/SKILL.md"
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/index.ts"
  - "infra/stacks/monitoring/monitors/teammate-traces.ts"
  - "packages/teammate/ARCHITECTURE.md"
  - "packages/teammate/behavior/capabilities/browser/browse.ts"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/browse.test.ts"
  - "packages/teammate/behavior/context/index.ts"
  - "packages/teammate/behavior/context/shell.ts"
  - "packages/teammate/behavior/context/telemetry.ts"
  - "packages/teammate/behavior/context/test/children.test.ts"
  - "packages/teammate/commands.ts"
  - "packages/teammate/test/failed-start.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): make a teammate's browser steps traceable end to end

[#13370](https://github.com/macro-inc/macro/pull/13370), merged 2026-12-03.

## Symptom

Browser automation traces could lack parent spans or context after a script ended abnormally. A timed-out process could also keep its output open.

## Root cause

Timed commands did not terminate the whole process group. Some script exits skipped telemetry flushing, and browser spans lacked computer and tab identifiers.

## Fix

Stop the timed process group in `behavior/context/shell.ts` and flush script spans on supported interruption paths. Flush single-command invocations in `commands.ts`, add browser span context, and configure dev trace retention.

## How it was found

An inspection of dev trace chains found missing parents for interrupted scripts and no spans flushed from single-command runs.

## Prevention

Extend `packages/teammate/behavior/context/test/children.test.ts`, `behavior/capabilities/browser/test/browse.test.ts`, and `test/failed-start.test.ts`.

## Prior art

None found.
