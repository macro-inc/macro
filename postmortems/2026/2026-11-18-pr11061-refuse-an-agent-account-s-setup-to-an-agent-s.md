---
pr: 11061
title: "fix(auth): refuse an agent account's setup to an agent's program"
date: 2026-11-18
area: "auth"
crates:
  - "authentication_service"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api.rs"
  - "services/authentication_service/src/api/middleware/mod.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_agent_setup.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_agent_setup/test.rs"
  - "services/authentication_service/src/api/user.rs"
  - "services/authentication_service/src/api/user/agent_setup.rs"
severity: user-facing
source: enriched
---

# fix(auth): refuse an agent account's setup to an agent's program

[#11061](https://github.com/macro-inc/macro/pull/11061), merged 2026-11-18.

## Symptom

An agent setup route that rotates the account API key could accept a program or bot caller.

## Root cause

The endpoint lacked the dedicated caller-type restriction for operator setup.

## Fix

Add `refuse_program_agent_setup` middleware in the authentication service, returning forbidden for programs and bots. Keep normal credential verification on the route.

## How it was found

_not recorded_

## Prevention

Added middleware cases in `refuse_program_agent_setup/test.rs`.

## Prior art

None found.
