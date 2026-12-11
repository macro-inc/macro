---
pr: 983
title: "fix(agent-permissions): answer CORS preflights and give agent teammates no policy"
date: 2026-12-11
area: "agent-permissions"
crates:
  - "agent_permissions"
  - "document_storage_service"
  - "macro_db_client"
  - "web"
paths:
  - "crates/ai/code_mode/agent_permissions/inbound/src/axum_router.rs"
  - "services/document_storage_service/src/api/split_by_flag_test.rs"
  - "services/document_storage_service/src/outbound/agent_permissions_directory.rs"
  - "services/document_storage_service/src/outbound/agent_permissions_directory/test.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/server.rs"
  - "services/document_storage_service/Cargo.toml"
  - "crates/macro_db/macro_db_client/migrations/20261211190152_drop_agent_teammate_permission_policies.up.sql"
  - "crates/macro_db/macro_db_client/migrations/20261211190152_drop_agent_teammate_permission_policies.down.sql"
  - "apps/web/src/features/agent-permissions/core/policy-holder.ts"
  - "apps/web/src/features/agent-permissions/core/policy-holder.test.ts"
  - "apps/web/src/features/agent-permissions/index.ts"
  - "apps/web/src/features/settings/Agents.tsx"
severity: user-facing
source: written
---

# fix(agent-permissions): answer CORS preflights and give agent teammates no policy

[#983](https://github.com/macro-inc/macro-internal/pull/983).

## Symptom

With `enable-agent-permissions` on, the create-agent form's Permissions
section said "Couldn't load these permissions." and a new agent got no
policy. An agent on an agent teammate's computer showed a Permissions
section, though teammates are not agents.

## Root cause

`split_by_flag` reads the caller's flag to choose the router with the
agent-permissions routes. A browser's CORS preflight carries no
credentials, so it always went to the router without them, whose docs merge
leaves a bare fallback without the CORS layer: 404, no CORS headers, and the
browser refused every cross-origin policy call. The split test pinned that
answer as "the same as before". Separately, the policy directory treated
every agent a person manages as eligible, including one bound to an agent
teammate's computer.

## Fix

Preflights to agent-permissions paths go to the router with the routes
(the CORS layer answers them; the real request is still split by the flag).
The directory refuses an agent whose harness is a teammate's computer, the
web hides its Permissions and doesn't offer it to follow, and a migration
drops teammates' existing policies.

## How it was found

Code reading of the form's error branch, then an `OPTIONS` preflight against
the dev and prod gateways: 404 without CORS headers on the policy routes,
200 with them on other DSS routes.

## Prevention

A DSS test asserts a preflight to every policy route, at every mount and
either flag value, gets the CORS answer and reads no flag. Directory and web
unit tests cover agents on teammates' computers.

## Prior art

None found.
