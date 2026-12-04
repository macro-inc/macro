---
pr: 8121
title: "fix(agent-context): include thread attachments in mention prompts"
date: 2026-10-29
area: "agent-context"
crates:
  - "agent_harness"
  - "agent_trigger"
  - "lexical-core"
  - "lexical-service"
  - "scheduled_action"
  - "trigger_context"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/trigger_router.rs"
  - "crates/agent_harness/src/inbound/kafka/test.rs"
  - "crates/agent_trigger/AGENTS.md"
  - "crates/agent_trigger/src/domain/broker_events/test.rs"
  - "crates/agent_trigger/src/outbound/discussion_context.rs"
  - "crates/agent_trigger/src/outbound/discussion_context/test.rs"
  - "crates/scheduled_action/src/outbound/event_content/routine_event.rs"
  - "crates/scheduled_action/src/outbound/event_content/routine_event/test.rs"
  - "crates/trigger_context/src/lib.rs"
  - "crates/trigger_context/src/test.rs"
  - "docs/agent-guide/channels.md"
  - "packages/lexical-core/tests/agent-trigger-context.test.ts"
  - "packages/lexical-core/utils/agent-context.ts"
  - "services/lexical-service/src/endpoints/agent-context.ts"
severity: user-facing
source: enriched
---

# fix(agent-context): include thread attachments in mention prompts

[#8121](https://github.com/macro-inc/macro/pull/8121), merged 2026-10-29.

## Symptom

An agent mentioned in a thread reply could not see an image attached to the root or an earlier reply.

## Root cause

The mention trigger included attachments on the triggering message but did not carry attachments with the other context messages.

## Fix

`trigger_context` carries per-message attachment metadata, and the harness fills in static file links. `trigger_router.rs` attaches first-turn thread media in mention-first order, deduplicates it, and caps the attachment count.

## How it was found

_not recorded_

## Prevention

`crates/trigger_context/src/test.rs`, `crates/agent_trigger/src/outbound/discussion_context/test.rs`, and `packages/lexical-core/tests/agent-trigger-context.test.ts` update coverage for attachment context and rendering.

## Prior art

- [#7009](https://github.com/macro-inc/macro/pull/7009): Earlier change to pass the mention prompt's thread and reply target.
