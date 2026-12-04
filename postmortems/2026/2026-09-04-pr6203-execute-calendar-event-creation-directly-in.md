---
pr: 6203
title: "fix(channel_bots): execute calendar event creation directly in channel mentions"
date: 2026-09-04
area: "channel_bots"
crates:
  - "agent_inmem"
  - "ai_tools"
  - "calendar_events"
  - "document_cognition_service"
  - "document_storage_service"
  - "email"
  - "mcp_service"
  - "memory"
  - "prompt"
  - "scheduled_action"
paths:
  - "crates/agent_inmem/src/outbound/rig_engine.rs"
  - "crates/ai_tools/src/bin/gen_ai_request_schemas.rs"
  - "crates/ai_tools/src/lib.rs"
  - "crates/ai_tools/src/test.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/email/src/inbound/toolset.rs"
  - "crates/memory/src/main.rs"
  - "crates/prompt/src/channel_mention.rs"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/tool_usage.rs"
  - "crates/prompt/src/user_tools.rs"
  - "docs/AGENT_GUIDE/channels.md"
  - "services/document_cognition_service/src/api/context/test.rs"
  - "services/document_cognition_service/src/main.rs"
  - "services/document_storage_service/src/main.rs"
  - "services/mcp_service/src/main.rs"
  - "services/mcp_service/src/tool_service/test.rs"
  - "services/scheduled_action/src/outbound/inprocess_executor/agent_task.rs"
severity: user-facing
source: backfilled
---

# fix(channel_bots): execute calendar event creation directly in channel mentions

[#6203](https://github.com/macro-inc/macro/pull/6203), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The a teammate channel bot used the chat toolset, where CreateCalendarEvent is a deferred user tool: in a channel nothing can execute the pending call, but `PendingUserExecution` reads as success to the model, so the bot claimed it created events that never existed. The bot now gets a dedicated `channel_bot_tools()` toolset where CreateCalendarEvent executes directly (as over MCP) and SendEmail is omitted, and the channel-mention prompt says tool calls execute immediately, to ask before creating events with attendees, and that email sending is unavailable from a channel.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
