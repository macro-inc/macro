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
source: backfilled
---

# fix(teammate): make a teammate's browser steps traceable end to end

[#13370](https://github.com/macro-inc/macro/pull/13370), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Teammate browser bugs (tabs, CAPTCHAs) couldn't be followed in dev Datadog. Over 3 days dev indexed about 89% of `macro-agent` spans through default sampling, and the traces it kept are connected end to end: the wake, then `RunCapabilityScript`, `agent.capability_script`, `browser.step` and `captcha.*`. The gaps were:

- **A script process that ended abnormally exported nothing.** That covers an unawaited rejection (Bun exits at once), an uncaught exception, a context build failure, or the time-limit kill. Its `browser.step` spans then pointed at `browser.request` parents that never arrived.
- **The time limit didn't stop a script under bwrap.** Killing bwrap left the script running and holding its output open, because bwrap passes no signal on.
- **`bin/agent <function>` never flushed its spans.**
- **Spans carried neither the computer nor the tab, and the spans' names are in `resource_name`, not `operation_name`.** So the obvious queries found nothing.
- **Dev has no APM retention filter for the teammate runtime**, so a span that sampling drops is gone after the 15-minute live window.

## Fix

- **The time limit stops the whole command.** A command run with one gets its own process group. At the limit the group gets SIGTERM, then SIGKILL 5 s later.
- **A script exports its spans however it ends.** `exec` ends its span on SIGTERM, an unhandled rejection or an uncaught exception, records `agent.script_interrupted`, and flushes for at most 3 s before exiting. `bin/agent <function>` flushes too.
- **New attributes:**
  - every span: `computer_id`;
  - `browser.step`: `browser.tab_index`, `browser.tab_count`, counts of tabs opened and closed, dialogs and downloads, and `browser.target_id` on page steps;
  - `browser.with_page`: `browser.target_id`.
- **`infra/stacks/monitoring`: a dev-only `datadog.ApmRetentionFilter`** for `service:macro-agent env:dev`, keeping all spans and whole traces. That is about 400 extra spans every 3 days. **It takes effect only when the monitoring stack is deployed.**
- **Docs:** a "Traces" section in `packages/teammate/ARCHITECTURE.md` covers the span chain, the ids on each span and the queries, for example `service:macro-agent @agent.wake_id:<id>` or `resource_name:browser.step @computer_id:<uuid>`. The `agent-session-analysis` skill points to it.

Not changed here: a command a script starts with its own time limit runs in its own process group, so stopping the script doesn't reach it. That was already true before this change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/browser/test/browse.test.ts`
- `packages/teammate/behavior/context/test/children.test.ts`
- `packages/teammate/test/failed-start.test.ts`

## Prior art

_not recorded_
