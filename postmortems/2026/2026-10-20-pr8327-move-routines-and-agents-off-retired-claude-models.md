---
pr: 8327
title: "fix(routines): move routines and agents off retired claude models"
date: 2026-10-20
area: "routines"
crates:
  - "macro_db_client"
paths:
  - ".agents/skills/upgrade-model/SKILL.md"
  - "crates/macro_db_client/migrations/20261019221542_upgrade_retired_claude_models.sql"
severity: user-facing
source: backfilled
---

# fix(routines): move routines and agents off retired claude models

[#8327](https://github.com/macro-inc/macro/pull/8327), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Routines and in-memory agents store their model as a literal id when they're created. No migration, runtime fallback or serde alias ever upgrades it, and paid plans skip the catalog check, so they keep calling retired models indefinitely.

Prod evidence (Datadog, `gen_ai.request.model`): every `claude-opus-4-6` call in the last 30 days came from `@Macro` agent sessions created at exactly 12:00 or 13:00 UTC on weekdays, i.e. two scheduled routines. `claude-opus-4-8` is still the largest Opus share overall. Opus 5.5 is also cheaper ($4/$20 against $5/$25 per million tokens).

## Fix

- **Migration `20261019221542_upgrade_retired_claude_models.sql`.** It maps any Anthropic `opus`/`sonnet`/`haiku` id, prefixed or bare and in old or new naming, to the current model of that tier: `anthropic/claude-opus-5-5`, `anthropic/claude-sonnet-5-5` or `anthropic/claude-haiku-4-5`.
- **Routines in scope:** `scheduled_action.task.model` for routines on the Macro runtime. That means model targets, the `@Macro` bot, or agents whose harness is in-memory. These rows also get `configuration_revision` bumped, so an editor holding the old revision conflicts instead of saving the retired model back.
- **Agents in scope:** `agent_configs.default_model` where `harness` is `in-memory` or `macro-inmem`.
- **Left alone:**
  - Cursor, Codex, Claude Cloud and macrod agents, which use their provider's own model ids.
  - Agent sessions, which keep the model they actually ran on.
  - Fable ids and non-Anthropic ids.
- **`upgrade-model` skill:** a new step says to ship this kind of migration whenever a model replaces an older one of the same tier.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
