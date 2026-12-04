---
pr: 7791
title: "fix(agents): stop a session creation race from reading as no access"
date: 2026-10-08
area: "agents"
crates:
  - "agent_session"
  - "entity_access"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-dd820f788c2b5bac399ee256110e3b596af68da7f9d30e4606ba1161e04f8a9d.json"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/core/agent-session/load-telemetry.ts"
  - "apps/web/src/lib/core/agent-session/recently-created.test.ts"
  - "apps/web/src/lib/core/agent-session/recently-created.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/entity_access/src/domain/ports.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/domain/service/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/agent_session.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "packages/sdk/generated/agent-harness/sdk.gen.ts"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
severity: user-facing
source: backfilled
---

# fix(agents): stop a session creation race from reading as no access

[#7791](https://github.com/macro-inc/macro/pull/7791), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **`entity_access` tells a missing session from a refused one.** No row answers 404; no grant still answers 401. They were indistinguishable before, so a read that had overtaken its own create looked exactly like a refusal.
- **Both refusals are now logged** with the session id, the viewer, and whether the row exists. This path emitted nothing at all — every denial we have on record is a client-side span, and none of them say why the server said no.
- **The web client waits out a refusal of a session this tab just created** — five retries over nine seconds — instead of reporting a dead end. Past that it is a failed load *with* a Retry, never denied access. Retries are counted on the load span (`not_ready_retries`) so the race stays measurable once the fix has stopped anyone noticing it.

The existence check runs only on the way to refusing, so a granted read costs nothing extra (pinned by a test).

## How it was found

_not recorded_

## Prevention

- `cargo test -p entity_access` — 526 passed (needs `--test-threads=4`; default parallelism exhausts Postgres connections)
- `cargo test -p agent_session` — 393 passed
- `bun run test src/features/block-agent` — 483 passed; `AgentSession` + `recently-created` — 58 passed
- `tsc --noEmit` clean, `just check` OK, clippy clean on both crates
- Offline build verified against the committed `.sqlx` cache

**Not verified in a browser.** The race is not reproducible on demand and the 404 half needs a local Rust stack. Both sides are covered by unit tests, but nobody has watched this in a real tab.

## Prior art

_not recorded_
