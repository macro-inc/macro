---
pr: 1302
title: "fix(agents): a resident on a paired machine answers only people who may run there"
date: 2026-12-12
area: "agents"
crates:
  - "agent_harness"
  - "harnesses"
  - "agent_harness_service"
  - "web"
  - "sdk"
  - "docs"
paths:
  - "apps/docs/AI/bring-your-own.mdx"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/harnessResident.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai/cloud_agents/harnesses/core/src/models.rs"
  - "crates/ai/sessions/agent_harness/core/src/model.rs"
  - "crates/ai/sessions/agent_harness/core/src/model/test.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/admission.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/runtime_access.rs"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
  - "postmortems/2026/2026-12-12-pr1302-a-resident-on-a-paired-machine-answers-only-people-who-may-run-there.md"
severity: user-facing
source: written
---

# fix(agents): a resident on a paired machine answers only people who may run there

[#1302](https://github.com/macro-inc/macro-internal/pull/1302).

## Symptom

A non-coding (resident) agent bound to a paired machine ran a prompt from
anyone who could reach it, including people with no role on that machine,
as long as the agent's owner kept access.

## Root cause

`RuntimeAccessFacts::may_run` matched `(true, _) => agent_owner_may_use`: for
residents the prompter's `harness_can_run` was read but ignored, on the
assumption that a resident speaks for its owner rather than running the
prompter's instructions. It runs the same coding CLI on the same machine.

## Fix

A named person must pass `harness_can_run` for residents too, and the owner
must still have access; a turn naming nobody still runs on the owner's access.
People refused get the existing "Ask its owner for access" sentence, and the
docs tell owners to share the machine with whoever should talk to it.

## How it was found

Code reading during a security review of machine-hosted sessions.

## Prevention

Unit tests on `may_run` and the refusal sentence, a harness test that a
resident refuses a prompt from someone without access, and the Postgres test
in `harness_bindings` now asserting a stranger is refused and the owner is not.

## Prior art

- [#1301](https://github.com/macro-inc/macro-internal/pull/1301): the same gate, extended from prompts to a person's answers and option changes.
- [#701](https://github.com/macro-inc/macro-internal/pull/701): one rule at the shared choke point rather than per path.
