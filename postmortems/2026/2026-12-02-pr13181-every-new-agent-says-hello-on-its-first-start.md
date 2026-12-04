---
pr: 13181
title: "fix(teammate): every new agent says hello on its first start, described or not"
date: 2026-12-02
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/heartbeat/schedules.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback-known-named.md"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback-known.md"
  - "packages/teammate/behavior/capabilities/identity/introduce-known.md"
  - "packages/teammate/behavior/capabilities/identity/prompt.ts"
  - "packages/teammate/behavior/capabilities/identity/test/identity.test.ts"
  - "packages/teammate/behavior/events/handlers/heartbeat.ts"
  - "packages/teammate/behavior/events/handlers/identity.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/eval/fixtures/work.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): every new agent says hello on its first start, described or not

[#13181](https://github.com/macro-inc/macro/pull/13181), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A new agent invited with a role or personality never said hello. The hello wake was scheduled only when the agent had no identity, and the invite's description (`config/persona.json`) counts as one. The `introduced` marker was written anyway, so nothing ever retried. Found on a preview with #13153 in the image: the schedules held no `introduce`, and the setup trace showed `agent.start.introduction` taking 1 ms and no wake.

## Fix

- A new agent's first start always schedules the hello wake (`ensureIntroduction`).
  - With a description, it introduces itself by it (`introduce-known.md`). Without one, it says it doesn't know yet what it is for (`introduce.md`). Both ask what to take on first.
  - The fixed fallback hello has matching variants.
- The `introduced` marker is written only once the owner has the hello: the wake's DM seen in its receipts, or the fallback sent. The schedule's `owesOwnerDm.deliveredFile` carries the path, and the scheduled-wake handler writes it.
- A restart before then keeps the `introduce` schedule it already has. A firing whose delivered file already exists runs nothing and removes the schedule, so the owner never gets a second hello.
- Agents that already have the marker are left alone.
- Tests:
  - a described agent still gets the hello, by its description;
  - a restart keeps the pending hello;
  - the marker is written only after delivery (the posted and fallback paths);
  - no second hello once delivered.
- Docs: `PROMPTS.md` first-wake row and `docs/design/agent-teammates.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts`
- `packages/teammate/behavior/capabilities/identity/test/identity.test.ts`
- `packages/teammate/behavior/prompt/test/prompts.test.ts`

## Prior art

_not recorded_
