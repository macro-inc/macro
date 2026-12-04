---
pr: 12992
title: "fix(teammate): label the charter's layers, answer in the reply when it can, and eval fixes"
date: 2026-12-02
area: "teammate"
crates:
  - "prompt"
  - "starter-agent"
  - "teammate"
paths:
  - "crates/prompt/AGENTS.md"
  - "packages/starter-agent/test/__snapshots__/template.test.ts.snap"
  - "packages/teammate/AGENTS.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/chat/reply.md"
  - "packages/teammate/behavior/capabilities/chat/rescue.md"
  - "packages/teammate/behavior/prompt/charter.ts"
  - "packages/teammate/behavior/prompt/charter/intro.md"
  - "packages/teammate/behavior/prompt/charter/macro.md"
  - "packages/teammate/behavior/prompt/charter/running.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "packages/teammate/eval/fixtures/chat.ts"
  - "packages/teammate/eval/fixtures/conversation.ts"
  - "packages/teammate/eval/run.ts"
  - "packages/teammate/eval/test/eval.test.ts"
  - "packages/teammate/eval/test/one-answer.test.ts"
  - "packages/teammate/eval/world/chat.ts"
  - "packages/teammate/eval/world/self.ts"
  - "packages/teammate/eval/world/state.ts"
severity: user-facing
source: enriched
---

# fix(teammate): label the charter's layers, answer in the reply when it can, and eval fixes

[#12992](https://github.com/macro-inc/macro/pull/12992), merged 2026-12-02.

## Symptom

The teammate prompt did not identify the owners of its charter layers. An evaluation also found that a simple checklist question was deferred to a later run.

## Root cause

The base, principles and owner instructions ran together in the composed prompt, and the reply guidance left quick-read questions open to deferral.

## Fix

Label the base and owner layers in `charter.ts` and its prompt files. Update reply guidance to answer questions achievable with a few quick reads and make the evaluation stand-in enforce a single reply.

## How it was found

_not recorded_

## Prevention

Update prompt snapshots and add reply coverage in `packages/teammate/eval/test/one-answer.test.ts`. Add a check that the shared mention rules match in `behavior/prompt/test/mention-tags.test.ts`.

## Prior art

None found.
