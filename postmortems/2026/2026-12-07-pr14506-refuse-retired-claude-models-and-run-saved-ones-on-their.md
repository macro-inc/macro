---
pr: 14506
title: "fix(agents): refuse retired models and run saved ones on their replacement"
date: 2026-12-07
area: "agents"
crates:
  - "agent_inmem"
  - "agent_loop"
  - "ai_chat"
  - "agent_harness_service"
  - "bots"
  - "anthropic"
  - "web"
paths:
  - ".agents/skills/upgrade-model/SKILL.md"
  - "Cargo.lock"
  - "apps/web/src/features/routines/queries/routine-draft.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/model.ts"
  - "apps/web/src/lib/queries/agents/agents.test.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai/cloud_agents/bots/core/src/models/test.rs"
  - "crates/ai/cloud_agents/bots/inbound/src/toolset/configure_agent.rs"
  - "crates/ai/cloud_agents/bots/inbound/src/toolset/test.rs"
  - "crates/ai/cloud_agents/bots/outbound/src/pg_bots_repo/tests.rs"
  - "crates/ai/primitives/agent_loop/src/error.rs"
  - "crates/ai/primitives/agent_loop/src/lib.rs"
  - "crates/ai/primitives/agent_loop/src/model/anthropic.rs"
  - "crates/ai/primitives/agent_loop/src/model/anthropic/test.rs"
  - "crates/ai/primitives/agent_loop/src/model/mod.rs"
  - "crates/ai/primitives/agent_loop/src/model/retired.rs"
  - "crates/ai/primitives/agent_loop/src/model/retired/test.rs"
  - "crates/ai/primitives/agent_loop/src/model/router.rs"
  - "crates/ai/primitives/agent_loop/src/test/test_router.rs"
  - "crates/ai/sessions/agent_inmem/core/src/agent.rs"
  - "crates/ai/sessions/agent_inmem/core/src/model_access.rs"
  - "crates/ai/sessions/agent_inmem/outbound/Cargo.toml"
  - "crates/ai/sessions/agent_inmem/outbound/src/manager.rs"
  - "crates/clients/vendors/anthropic/src/types/response/stream_types.rs"
  - "crates/comms/ai_chat/core/Cargo.toml"
  - "crates/comms/ai_chat/core/src/models/mod.rs"
  - "crates/comms/ai_chat/core/src/models/model_access.rs"
  - "crates/comms/ai_chat/core/src/service/model_access/test.rs"
  - "postmortems/2026/2026-12-07-pr14506-refuse-retired-claude-models-and-run-saved-ones-on-their.md"
  - "services/agent_harness_service/src/anthropic_gateway.rs"
  - "services/agent_harness_service/src/anthropic_gateway/test.rs"
  - "services/agent_harness_service/src/cognition/api/database_query.rs"
  - "services/agent_harness_service/src/cognition/api/stream/chat_message.rs"
  - "services/agent_harness_service/src/cognition/api/structured_completion.rs"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: written
---

# fix(agents): refuse retired models and run saved ones on their replacement

[#14506](https://github.com/macro-inc/macro/pull/14506), merged 2026-12-07.

## Symptom

An agent saved with `anthropic/claude-sonnet-4-5` failed its first turn after
Anthropic retired that model on 2026-11-30: the request reached Anthropic and
came back `404 not_found_error`, and the agent replied that it hit an error.

## Root cause

`POST /agents` stores any non-empty model string, `current_model` only knew
models Macro took out of its own catalog, and `ModelRouter::route` passes an
`anthropic/…` id to the API verbatim. Nothing knew which Claude ids Anthropic
had retired. The `ConfigureAgent` tool description also suggested
`claude-sonnet-4-5` as its example id.

## Fix

`agent_loop` gained backend model release channels, the same lines as the web
selector's registry. A model's channel and release are read from its id. A
release below its channel's provider floor is retired upstream: the router
refuses it with `AgentError::RetiredModel`, and the Anthropic session gateway
names the channel's current allowed release. A saved selection missing from
`CHAT_MODELS` runs on its channel's current release there, which replaces the
`RETIRED_MODELS` id table. The tool description example is now
`claude-sonnet-5-5`.

## How it was found

Anthropic's retirement notice reported one failed request from a local
development key. The local Tempo trace for that minute showed a task assigned to
a local in-memory agent whose session ran `anthropic/claude-sonnet-4-5`, and the
local database showed the agent created with that model through `POST /agents`.

## Prevention

Tests cover reading ids as channel releases (dated snapshots, `-latest`,
variants), the provider floors, the catalog mapping, the router refusing
retired releases while dropped-but-served ones still route, and the gateway
refusing them without calling Anthropic. The `upgrade-model` skill now says to
raise a channel's provider floor when a provider retires releases.

## Prior art

- [#8327](https://github.com/macro-inc/macro/pull/8327): moved routines and agents off retired Claude models with a one-off migration; saved ids came back, so this maps them at read time instead.
- [#12000](https://github.com/macro-inc/macro/pull/12000): added `RETIRED_MODELS` and read-time mapping for models Macro retired from its catalog; this replaces that table with release channels and adds provider retirement.
