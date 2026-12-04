---
pr: 10944
title: "fix(sdk-mcp): tool names and descriptions that pass OpenAI's tool review"
date: 2026-11-17
area: "sdk-mcp"
crates:
  - "calendar_scheduling"
  - "sdk"
  - "sdk-mcp"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-calendar/generated/schemas/bookingLinkEvent.ts"
  - "apps/web/src/lib/service-clients/service-calendar/openapi.json"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/calendar_scheduling/src/domain/booking_link_models.rs"
  - "packages/sdk-mcp/AGENTS.md"
  - "packages/sdk-mcp/scripts/generate.ts"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk-mcp/src/tools.test.ts"
  - "packages/sdk/generated/calendar/types.gen.ts"
  - "packages/sdk/specs/calendar.json"
  - "packages/sdk/src/entities/ai/namespace.ts"
  - "packages/sdk/src/entities/calendar/booking-namespace.ts"
  - "packages/sdk/src/entities/entity.ts"
  - "packages/sdk/src/entities/foreign/namespace.ts"
  - "packages/sdk/src/entities/harnesses/namespace.ts"
  - "packages/sdk/src/entities/me/namespace.ts"
  - "packages/sdk/src/entities/referrals/namespace.ts"
  - "packages/sdk/src/entities/teams/team.ts"
  - "packages/sdk/src/entities/web/namespace.ts"
severity: user-facing
source: enriched
---

# fix(sdk-mcp): tool names and descriptions that pass OpenAI's tool review

[#10944](https://github.com/macro-inc/macro/pull/10944), merged 2026-11-17.

## Symptom

The ChatGPT tool scan flagged unclear names, descriptions, and read/write hints.

## Root cause

The tool generation pipeline inherited those values from SDK TSDoc and generator group names.

## Fix

The SDK docs correct hint and routing text, and the generator changes ambiguous tool group names. The revised descriptions are carried into generated MCP tools.

## How it was found

A provider tool scan flagged 39 entries and the findings were traced to their source metadata.

## Prevention

No new regression test added.

## Prior art

- [#10890](https://github.com/macro-inc/macro/pull/10890): Updated privacy and hint handling in the same generated tool surface.
