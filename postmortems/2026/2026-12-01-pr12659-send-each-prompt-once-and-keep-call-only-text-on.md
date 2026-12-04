---
pr: 12659
title: "fix(teammate): send each prompt once and keep call-only text on calls"
date: 2026-12-01
area: "teammate"
crates:
  - "starter-agent"
  - "teammate"
paths:
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/AGENTS.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/agent/claude.ts"
  - "packages/teammate/behavior/agent/test/claude.test.ts"
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/guidance.md"
  - "packages/teammate/behavior/capabilities/calls/rules.md"
  - "packages/teammate/behavior/capabilities/calls/test/brain.test.ts"
  - "packages/teammate/behavior/capabilities/chat/reply.md"
  - "packages/teammate/behavior/capabilities/heartbeat/live.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/prompt.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/repository.md"
  - "packages/teammate/behavior/capabilities/heartbeat/test/tick.test.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/tick.md"
  - "packages/teammate/behavior/capabilities/heartbeat/tick.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/behavior/prompt/test/prompts.test.ts"
  - "packages/teammate/index.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): send each prompt once and keep call-only text on calls

[#12659](https://github.com/macro-inc/macro/pull/12659), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The prompt map (`packages/teammate/PROMPTS.md`, part 2) listed wording fixes
to make once the package stack landed: a reply's messages reached the model
twice, a call that hadn't learned who it is got no "you are new" text but did
get the repository's developer guide, call-only tools sat in every wake's
charter, the tool-name rule was written twice, and every heartbeat tick
carried repository recipes whether or not that section was present.

## Fix

- A request that already shows its event's data (a reply's conversation)
  gets only the event's name, not the payload again (`shownInRequest` on the
  Claude brain).
- Calls: an agent with no identity gets the unknown-identity text; the call
  brain runs with no setting sources, like a wake, so the repository's
  `CLAUDE.md` stays out; its charter is headed "Your charter".
- The charter's Calls section keeps what a wake needs; on-call manner moves to
  the call rules, which only calls get.
- The reply request points at the charter's "Talking in Macro" for the
  tool-name rule instead of restating it.
- The heartbeat adds its repository recipes only when the snapshot has a
  repository section.

Every wording change shows as a snapshot diff. Left for later, and why, is in
`PROMPTS.md`. The package version is unchanged: a bump changes the root lock
and with it the node_modules hashes, so it goes with the next release.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/agent/test/claude.test.ts`
- `packages/teammate/behavior/capabilities/calls/test/brain.test.ts`
- `packages/teammate/behavior/capabilities/heartbeat/test/tick.test.ts`
- `packages/teammate/behavior/prompt/test/prompts.test.ts`

## Prior art

_not recorded_
