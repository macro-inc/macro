---
pr: 1301
title: "fix(agents): require machine access to answer, reconfigure or prompt agents on a paired machine"
date: 2026-12-12
area: "agents"
crates:
  - "docs"
  - "agent_harness"
  - "agent_session"
  - "agent_harness_service"
  - "web"
paths:
  - "apps/docs/AI/bring-your-own.mdx"
  - "apps/web/src/features/agent-interactions/primitives/create-interaction-controller.test.ts"
  - "apps/web/src/features/agent-interactions/primitives/create-interaction-controller.ts"
  - "crates/ai/sessions/agent_harness/AGENTS.md"
  - "crates/ai/sessions/agent_harness/core/src/model.rs"
  - "crates/ai/sessions/agent_harness/core/src/ports.rs"
  - "crates/ai/sessions/agent_harness/core/src/runtime_registry.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/admission.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/lifecycle.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/queue.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/runtime_access.rs"
  - "crates/ai/sessions/agent_harness/core/src/testing/bench.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test/subagents.rs"
  - "docs/agent-guide/settings.md"
  - "services/agent_harness_service/src/computers/wake.rs"
  - "services/agent_harness_service/src/computers/wake/test.rs"
  - "postmortems/2026/2026-12-12-pr1301-require-machine-access-to-answer-reconfigure-or-prompt-agents-on-a-paired-machine.md"
severity: user-facing
source: written
---

# fix(agents): require machine access to answer, reconfigure or prompt agents on a paired machine

[#1301](https://github.com/macro-inc/macro-internal/pull/1301).

## Symptom

On a session running on a paired machine, anyone with edit access to the
session could answer the agent's permission requests and questions and change
its model or options, without a role on the machine. A request that named no
person was held to the agent owner's access rather than refused.

## Root cause

`runtime_refusal` checked only `AgentAction::Prompt`, so every other control
skipped the machine's `harness_can_run`. `RuntimeAccessFacts::may_run` treated a
missing actor as an internal turn and used the agent owner's access, but a bot
credential with no acting user reaches the control route and a queued-prompt
edit with no actor too.

## Fix

A `RuntimeGate` classifies actions: turns keep `may_run`; permission and
elicitation answers and model or option changes from a person need
`harness_can_run`; Stop and Compact stay open. Controls and queue edits naming
nobody are refused on a bound machine at the recipient (`personless_refusal`),
which only external callers reach without an actor, so the harness's own
actor-less actions keep working. A person's action is also refused while the
session is attached to a machine its agent no longer binds to.

## How it was found

Code reading during a security review of machine-hosted sessions.

## Prevention

Tests in `service::test::runtime_access` cover each person control, the
actor-less internal paths, personless controls and edits, and a session left
attached after its agent is unbound; the router test pins that adoption needs
a bound agent. `RuntimeConnections::harness_of_connection` is required, so no
wrapper drops it.

## Prior art

- [#701](https://github.com/macro-inc/macro-internal/pull/701): a gate on one path misses the others; put it at the shared choke point.
- [#664](https://github.com/macro-inc/macro-internal/pull/664): the staff gate sat only in the queue match and open paths bypassed it.
- [#10586](https://github.com/macro-inc/macro/pull/10586): program principals passed user-only checks; human decisions refuse them.
