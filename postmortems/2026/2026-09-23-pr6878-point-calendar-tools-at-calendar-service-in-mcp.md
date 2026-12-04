---
pr: 6878
title: "fix(ai_tools): point calendar tools at calendar-service in MCP and DCS"
date: 2026-09-23
area: "ai_tools"
crates:
  - "ai_tools"
  - "document_cognition_service"
  - "mcp_service"
paths:
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "services/document_cognition_service/src/api/context/test.rs"
  - "services/document_cognition_service/src/main.rs"
  - "services/mcp_service/src/context.rs"
severity: user-facing
source: enriched
---

# fix(ai_tools): point calendar tools at calendar-service in MCP and DCS

[#6878](https://github.com/macro-inc/macro/pull/6878), merged 2026-09-23.

## Symptom

Calendar tools in MCP and document-cognition chats returned an event-not-found error.

## Root cause

Their tool contexts passed the email service base URL to the calendar mutation client, so the requests reached the email gateway path.

## Fix

Require `CalendarServiceUrl` in `build_calendar_tool_context` and use it at every call site. The typed argument prevents another service's URL from being passed.

## How it was found

_not recorded_

## Prevention

Updated the context fixture in `services/document_cognition_service/src/api/context/test.rs` to use the typed URL.

## Prior art

- [#6747](https://github.com/macro-inc/macro/pull/6747): Corrected the calendar base URL in the agent-harness call path.
