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
source: backfilled
---

# fix(auth): refuse an agent account's setup to an agent's program

[#11061](https://github.com/macro-inc/macro/pull/11061), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`POST /user/agent_setup` returns the agent account's API key and replaces the one the account had. That key never expires. An agent account's own code-mode program could call the route before setup is confirmed. It could then return the new key to the model, or swap the key out from under the account's operator.

## Fix

- A route layer refuses with 403:
  - a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`);
  - a bot.

  A credential that does not verify is rejected by the layer. The message says the operator finishes setup in the browser, signed in as the agent.
- The web app's agent setup page calls the route with the agent's session, so it is unaffected.
- `services/authentication_service/AGENTS.md` notes the rule.

Red/green: `a_program_cannot_finish_an_agents_setup` failed against a pass-through stub, where the program got 200. It passes now, and the agent's own session still finishes setup.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
