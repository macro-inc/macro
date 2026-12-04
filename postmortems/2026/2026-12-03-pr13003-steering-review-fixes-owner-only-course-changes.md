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
source: backfilled
---

# fix(teammate): steering review fixes: owner-only course changes, no lost notes

[#13003](https://github.com/macro-inc/macro/pull/13003), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- New steer tests: a reply's job with no channel is refused, leftover messages go back when the answering job can't be saved, a claimed note is recovered after a restart, and an unpublished note throws.
- Locally: 925 teammate tests pass, starter-agent template tests pass, typecheck is clean, and `just check` is clean.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
