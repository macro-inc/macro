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
source: backfilled
---

# fix(teammate): report a failed start, and don't let an unknown agent.json key stop one

[#13270](https://github.com/macro-inc/macro/pull/13270), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A new teammate's `agent.json` is rendered from `packages/starter-agent`, which is built into the harness (`crates/agent_git`). The runtime is baked into the computer's image. So a harness can be newer than the image's runtime.

On dev, the harness had `mcpCallsPerWake` and `mcpCallsPerDay` in `agent.example.json` (#12663), but the image's runtime predated them. That runtime parsed `agent.json` with a strict schema and threw at module load, before telemetry started. The agent exited 78 in a loop with no span. The harness redelivered it every 20 s and gave up after 3 minutes with a bare `agent_not_started`. The only record of why was the guest's journal.

## Fix

- **A start that fails on its configuration is reported.** `bin/agent run` now exports one `agent.start.failed` span before exiting 78. The span has `agent.start.failure=configuration` and `error.message`, and joins the setup trace. Its agent id is `unconfigured` until settings are read; the OTLP headers still name the computer. The flush is bounded by `startFlushLimitMs`, and a report that fails still exits 78. The message names files and keys, never values: agent.json's JSON parse error no longer quotes the file, and the message is masked. `list`, `describe` and `exec` are unchanged.
- **Unknown `agent.json` keys are ignored and reported, not fatal.**
  - The strict schema only existed to catch a key left over from the move to `config/models.json` (#12714). Nothing else depends on it.
  - An unknown key now gives a `teammate.settings.unknown_keys` warning, a `settings.unknown_keys` attribute on `agent.start`, and a "Your settings" note in the heartbeat. The note's text is in `settings.md`. A wrong value still stops the start.
  - A test fails if `agent.example.json` holds a key this runtime doesn't read.
- **Docs:** the starter-agent README and AGENTS.md, `packages/teammate/ARCHITECTURE.md` and `docs/design/agent-teammates.md` state the template/runtime contract. Until every image carries this runtime, a new template key still has to wait for the images that read it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/context/test/settings.test.ts`
- `packages/teammate/behavior/context/test/start-trace.test.ts`
- `packages/teammate/behavior/prompt/test/prompts.test.ts`
- `packages/teammate/test/failed-start.test.ts`

## Prior art

_not recorded_
