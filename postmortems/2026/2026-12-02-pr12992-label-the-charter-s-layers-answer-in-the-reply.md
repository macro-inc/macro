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
source: backfilled
---

# fix(teammate): label the charter's layers, answer in the reply when it can, and eval fixes

[#12992](https://github.com/macro-inc/macro/pull/12992), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Prompt fixes from review, evals and the audit. First, the composed system prompt ran the packaged base rules straight into the teammate's own principles and its owner's `AGENT.md`, so nothing in it said whose each part was.

## Fix

- `charter/intro.md` now opens the packaged base (L0) with `# From Macro, who made you`, plus a line saying these rules are Macro's, are the same for every teammate, and come before the teammate's principles and its owner's instructions.
- `charter.ts` puts `# From your owner` before the text of `AGENT.md`. The principles layer keeps its own heading.
- `PROMPTS.md` describes the layers and their headings, for the wake and for calls.
- Reply first: in an eval on Pi, a teammate asked what was left on a checklist posted in a channel handed the question to a later task and replied "on it". `chat/reply.md` and `charter/running.md` now say that a message a few quick reads answer is answered in that run, and that its post is the answer. Only real work is handed over with `doLater`: anything that needs the computer, makes more than a small change, or takes more than a minute or two. The `chat-dm-checklist` eval case now fails a run that hands the question over.
- From a full eval on Pi:
  - A quick capability script, or one small action (the one email, message or task asked for), is answered in the reply run.
  - A reply may look up who or what is meant before handing work over. It then asks which one in a line, or names its choice in the `ack`.
  - The eval's chat stand-in now refuses a reply run's second post in one place, as the real chat does (`AlreadyAnswered`), so duplicate replies in the eval came from the stand-in. A test covers it.
  - The "led with the answer" check counts a mention chip as one word, not its JSON.
- `packages/teammate/AGENTS.md` and `crates/prompt/AGENTS.md` describe the charter's layers and the shared mention rules (from the audit).
- The charter snapshots are regenerated.

Stacked on #12903. It retargets to main once #12903 merges.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/eval/test/eval.test.ts`
- `packages/teammate/eval/test/one-answer.test.ts`

## Prior art

_not recorded_
