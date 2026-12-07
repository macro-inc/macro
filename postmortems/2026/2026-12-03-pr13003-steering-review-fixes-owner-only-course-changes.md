---
pr: 13003
title: "fix(teammate): steering review fixes: owner-only course changes, no lost notes"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/chat/passed-on.md"
  - "packages/teammate/behavior/capabilities/chat/reply.md"
  - "packages/teammate/behavior/capabilities/chat/test/listener.test.ts"
  - "packages/teammate/behavior/capabilities/steer/context.ts"
  - "packages/teammate/behavior/capabilities/steer/index.ts"
  - "packages/teammate/behavior/capabilities/steer/jobs.md"
  - "packages/teammate/behavior/capabilities/steer/notes.md"
  - "packages/teammate/behavior/capabilities/steer/notes.ts"
  - "packages/teammate/behavior/capabilities/steer/steered.md"
  - "packages/teammate/behavior/capabilities/steer/test/notes.test.ts"
  - "packages/teammate/behavior/capabilities/steer/test/steer.test.ts"
  - "packages/teammate/behavior/events/handlers/chat.ts"
  - "packages/teammate/behavior/events/handlers/steer.ts"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
severity: user-facing
source: enriched
---

# fix(teammate): steering review fixes: owner-only course changes, no lost notes

[#13003](https://github.com/macro-inc/macro/pull/13003), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The steering prompts treated any relayed message as authority to change a running job and made inaccurate assumptions about note freshness and job state.

## Fix

`passed-on.md` and `steered.md` restrict course changes to owner instructions. The steering code requeues a claimed note that was never read, and the prompts handle unsuccessful steering and older notes.

## How it was found

_not recorded_

## Prevention

`packages/teammate/behavior/capabilities/steer/test/notes.test.ts` and `steer.test.ts` cover steering behavior, alongside the chat listener tests and prompt snapshots.

## Prior art

- [#12958](https://github.com/macro-inc/macro/pull/12958): introduced the steering behavior addressed by the review.
