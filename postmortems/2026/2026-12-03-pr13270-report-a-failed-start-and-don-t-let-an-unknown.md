---
pr: 13270
title: "fix(teammate): report a failed start, and don't let an unknown agent.json key stop one"
date: 2026-12-03
area: "teammate"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "packages/starter-agent/AGENTS.md"
  - "packages/starter-agent/README.md"
  - "packages/teammate/ARCHITECTURE.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/context/config.ts"
  - "packages/teammate/behavior/context/index.ts"
  - "packages/teammate/behavior/context/settings.md"
  - "packages/teammate/behavior/context/settings.ts"
  - "packages/teammate/behavior/context/telemetry.ts"
  - "packages/teammate/behavior/context/test/settings.test.ts"
  - "packages/teammate/behavior/context/test/start-trace.test.ts"
  - "packages/teammate/behavior/index.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/commands.ts"
  - "packages/teammate/index.ts"
  - "packages/teammate/test/failed-start.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): report a failed start, and don't let an unknown agent.json key stop one

[#13270](https://github.com/macro-inc/macro/pull/13270), merged 2026-12-03.

## Symptom

New agent teammates could fail to start and report only `agent_not_started`.

## Root cause

The harness rendered configuration fields that an older image's strict runtime schema rejected before telemetry started.

## Fix

The teammate settings loader ignores and reports unknown keys, so newer templates can run on older images. The agent launcher emits an `agent.start.failed` span before exiting on invalid configuration.

## How it was found

Development startup retries ended in `agent_not_started`, while the guest journal showed configuration parsing failures.

## Prevention

`packages/teammate/behavior/context/test/settings.test.ts`, `start-trace.test.ts`, and `packages/teammate/test/failed-start.test.ts` cover settings compatibility and startup reporting.

## Prior art

None found.
