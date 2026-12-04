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
source: backfilled
---

# fix(agent-context): include thread attachments in mention prompts

[#8121](https://github.com/macro-inc/macro/pull/8121), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

When someone mentions an agent in a thread reply, only files on the
mentioning message reached the agent. An image on the thread root or an
earlier reply never appeared in `<m-agent-context>` or as a prompt
attachment, so the agent said the screenshot did not come through.

## Fix

Each `ContextMessage` carries its attachments on the trigger wire. The
harness fills each static file's `url` from `StaticFileLinks` (the same
`StaticFileServiceUrl` the ACP links use), and the XML lists
`<attachment type id url/>` on every message.

```
mention message files ──┐
thread root / replies ──┴──► ACP resource_links on the first turn
                              (mention first, deduped, cap 8)
quote + channel background ─► XML only
follow-up in a session ─────► its own files only
```

Context messages are read under the invoking user's access receipt, so
only files the user can see are listed or attached.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/agent-trigger-context.test.ts`

## Prior art

_not recorded_
