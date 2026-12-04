---
pr: 9741
title: "fix(agent_trigger): keep attachment-only messages in agent context"
date: 2026-11-05
area: "agent_trigger"
crates:
  - "agent_trigger"
paths:
  - "crates/agent_trigger/src/outbound/discussion_context.rs"
  - "crates/agent_trigger/src/outbound/discussion_context/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent_trigger): keep attachment-only messages in agent context

[#9741](https://github.com/macro-inc/macro/pull/9741), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

A document shared with no text starts a thread whose root body is blank. The agent context reader dropped any message without text, so the thread root and its attachment never reached the prompt. Mentioning the agent in that thread made it answer about unrelated channel background.

## Fix

- A message is readable when it is live and has text **or** attachments. The same check covers the thread root, channel background, top-level prompts and quoted messages.
- The prompt-append check in `prompt_thread` now uses the same predicate.
- Regression test: an attachment-only thread root and an attachment-only background message both reach the context with their documents.

The TS composer in `packages/lexical-core` already renders `<attachment>` children on a message with an empty body, so no change is needed there.

MACRO-4405

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
