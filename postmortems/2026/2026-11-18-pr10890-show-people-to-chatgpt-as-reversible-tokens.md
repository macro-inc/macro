---
pr: 10890
title: "fix(mcp-chatgpt): show people to ChatGPT as reversible tokens"
date: 2026-11-18
area: "mcp-chatgpt"
crates:
  - "calendar_scheduling"
  - "mcp-chatgpt-worker"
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
  - "packages/sdk-mcp/src/tools.ts"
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
  - "services/mcp-chatgpt-worker/AGENTS.md"
  - "services/mcp-chatgpt-worker/src/app.test.ts"
  - "services/mcp-chatgpt-worker/src/app.ts"
  - "services/mcp-chatgpt-worker/src/config.ts"
  - "services/mcp-chatgpt-worker/src/person-tokens.ts"
  - "services/mcp-chatgpt-worker/src/replace-all.test.ts"
  - "services/mcp-chatgpt-worker/src/replace-all.ts"
  - "services/mcp-chatgpt-worker/wrangler.jsonc"
severity: user-facing
source: enriched
---

# fix(mcp-chatgpt): show people to ChatGPT as reversible tokens

[#10890](https://github.com/macro-inc/macro/pull/10890), merged 2026-11-18.

## Symptom

The ChatGPT plugin review rejected tool responses that exposed personal identifiers and flagged tool hints.

## Root cause

Tool results returned raw person identifiers in values and related text, and generated hints did not consistently describe read and write behavior.

## Fix

The worker substitutes viewer-bound opaque person tokens and restores the underlying values for later tool arguments. The SDK MCP generator updates tool groups and hint metadata.

## How it was found

Provider review and a test-account search response surfaced the exposed identifier fields.

## Prevention

`packages/sdk-mcp/src/tools.test.ts` and the worker token tests cover generated tool annotations and person token round trips.

## Prior art

None found.
