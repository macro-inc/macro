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
source: backfilled
---

# fix(ai_tools): point calendar tools at calendar-service in MCP and DCS

[#6878](https://github.com/macro-inc/macro/pull/6878), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since release v2026.9.22.0, calendar tools in Macro MCP and document-cognition chats fail with "The calendar event was not found". Both services built the calendar tool context with the email-service base URL, so the calendar-service mutation client's root-relative `/calendars` and `/events` requests went to `<gateway>/email/*` and got 404s; #6747 had fixed only the agent-harness path in `ai_tools::build_context`. `build_calendar_tool_context` now takes a typed `macro_service_urls::CalendarServiceUrl` instead of a `String`, so no caller can pass another service's base, and all three callers pass `CalendarServiceUrl::new()?`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
