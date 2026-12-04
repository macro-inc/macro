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
source: backfilled
---

# fix(mcp-chatgpt): show people to ChatGPT as reversible tokens

[#10890](https://github.com/macro-inc/macro/pull/10890), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

OpenAI rejected the ChatGPT plugin: a tool call returns personal identifiers the request does not need, and its tool scan flagged the read/write hints.

## Fix

Every Macro user id and email in a tool result becomes an opaque person token (AES-GCM under the new `PERSON_TOKEN_KEY` Worker secret, bound to the viewer, no stored map) that turns back into the original in a call's arguments, `people_read` exchanges a token for a name and email, and non-read tools are open-world, destructive unless every operation only creates (kept: the other half of the same review finding); no tool filtering, every tool stays offered. Deploying needs `PERSON_TOKEN_KEY` set first in dev and prod (`openssl rand -base64 32 | bunx wrangler secret put PERSON_TOKEN_KEY --env <env>`); the Worker refuses to start without it.

## How it was found

_not recorded_

## Prevention

Worker tests for tokenizing results (values, keys, mention markup, free text), round-tripping a token into a task's assignees, a token not opening for another user, forged tokens refused before Macro is called, `people_read`, the required secret, and the async `replaceAll` helper (`src/replace-all.ts`). Base64url is the runtime's `Buffer` (nodejs_compat), checked under `wrangler dev`. Earlier: ran the handler locally against prod as a test account: search and task search returned zero ids or emails; `people_read` returned the person; a task created with a token as assignee was assigned to the real user (then deleted). `wrangler deploy --dry-run` bundles. Not yet tried in ChatGPT: that needs the secret and a deploy.

## Prior art

_not recorded_
