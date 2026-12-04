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
source: backfilled
---

# fix(sdk-mcp): tool names and descriptions that pass OpenAI's tool review

[#10944](https://github.com/macro-inc/macro/pull/10944), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

ChatGPT should get the full tool surface, with the names and descriptions OpenAI's tool scan flagged fixed at the source so every generated MCP gets the better docs.

## Fix

SDK TSDoc fixes the hint tags and routing text (web reads, invites send, ai.decide reads, no "preferred" steering in booking links). The sdk-mcp generator renames unclear groups (core → account_managers, comments, me; foreign → linked_items; harnesses → agent_hosts), points `macro.*` references at MCP tools, and drops `{a teammate}` markup, all stacked on the person-token PR with nothing filtered.

## How it was found

_not recorded_

## Prevention

Scan findings checked one by one against the regenerated tools:
- destructiveHint (19) and openWorldHint (9): already fixed by the base PR's annotation rule.
- Unclear names (8: core_*, foreign_*, harnesses_*) and overclaiming descriptions (ai_read, core_*): fixed by the renames and rewritten routing.
- Promotional or inconsistent names (4): web_write → web_read, referrals_delete → referrals_send, Team.invite → teams_send. users_delete keeps its name; its one operation now says it clears a property value and keeps the user.
- calendar_write comparing with alternatives: the "(preferred)" / "Prefer this for a Macro booking" lines are gone, in the Rust doc and every generated copy.
- Not fixable with docs, left offered: ai_write (`ai.structuredCompletion` can run Macro's AI toolsets, so its operations aren't individually exposed), and the 14 "needs further review" flags, which are OpenAI's generic flag on agent, AI and messaging tools.

Tests: sdk-mcp tests (snapshots updated, plus new tests for no SDK references or `{a teammate}` in descriptions and no core/foreign/harnesses names), worker tests, code-mode-sdk and sdk-docs tests, `just check` (biome clean; this shell has no cargo-shear). Ran live against prod as a test user through `runOperation`: web_read web.search, agent_hosts_read, linked_items_read, me_read, account_managers_read and ai_read ai.decide all returned results.

## Prior art

_not recorded_
