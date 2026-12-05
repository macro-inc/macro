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
source: enriched
---

# fix(agent_trigger): keep attachment-only messages in agent context

[#9741](https://github.com/macro-inc/macro/pull/9741), merged 2026-11-05.

## Symptom

An agent mentioned in a thread could miss a document shared as the thread root without accompanying text.

## Root cause

In `agent_trigger/src/outbound/discussion_context.rs`, the readability check required nonblank text and discarded attachment-only messages.

## Fix

The shared predicate accepts live messages with text or attachments. Thread root, background, quoted, and prompt paths use it.

## How it was found

_not recorded_

## Prevention

`discussion_context/test.rs` covers attachment-only roots and background messages.

## Prior art

- [#8121](https://github.com/macro-inc/macro/pull/8121): Added thread attachments to mention prompt context.
