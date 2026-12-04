---
pr: 13427
title: "fix(auth): keep an agent's SDK token when its setup page is opened again"
date: 2026-12-03
area: "auth"
crates:
  - "authentication_service"
  - "sdk"
  - "user_api_key"
  - "web"
paths:
  - ".sqlx/query-0e5b0741bec92c6c0f40241bc056272321b30e5509ac7f254bdb1ea2f383dc36.json"
  - "apps/web/src/features/agent-setup/agent-setup-page.tsx"
  - "apps/web/src/features/agent-setup/core/agent-setup-markdown.test.ts"
  - "apps/web/src/features/agent-setup/core/agent-setup-markdown.ts"
  - "apps/web/src/lib/i18n/locales/en/agent-setup.ts"
  - "apps/web/src/lib/queries/auth/agent-setup.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/agentSetupParams.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/agentSetupResponse.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/agentSetupResponseApiKey.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/user_api_key/src/domain/ports.rs"
  - "crates/user_api_key/src/domain/service.rs"
  - "crates/user_api_key/src/domain/service/test.rs"
  - "crates/user_api_key/src/outbound/pg_user_api_keys_repo.rs"
  - "crates/user_api_key/src/outbound/pg_user_api_keys_repo/tests.rs"
  - "docs/agent-guide/login.md"
  - "packages/sdk/generated/auth/sdk.gen.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/user/agent_setup.rs"
  - "services/authentication_service/src/service/user/agent_signup.rs"
severity: user-facing
source: backfilled
---

# fix(auth): keep an agent's SDK token when its setup page is opened again

[#13427](https://github.com/macro-inc/macro/pull/13427), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

An agent account's SDK token was silently revoked when the account opened the app again before confirming setup, so the agent's SDK calls started returning 401.

## Fix

`POST /user/agent_setup` now mints the setup token only when the account holds none and otherwise answers with no `api_key`, replacing it only when asked with `?rotate=true`. The setup page shows that the token was already issued, with a "Get a new token (the old one stops working)" button that sends the rotate.

## How it was found

_not recorded_

## Prevention

- New DB tests in `user_api_key` (`sqlx::test`): two setup mints without rotate leave the first key authorizing and mint nothing the second time; a replace then revokes it and the new key authorizes; two racing first mints create exactly one key.
- Unit test for the setup page's markdown in both states (new token, already issued).
- `EXPLAIN (ANALYZE, BUFFERS)` of the new insert on 200k seeded keys: index scan on `UserApiKey_user_id_created_at_id_idx` by `user_id`, 7 buffers, 0.05 ms; the row lock is a primary-key lookup.
- Deploy skew: a cached web bundle from before this change, against the new backend, renders a repeat visit's token as a literal `null` and keeps the old "reloading replaces it" copy (the token itself stays live). Ship the web app and the backend in the same release.
- Screenshots of the real setup page in a backend-free harness (queries stubbed to answer like the endpoint). Before this change every visit looked like the first one, with a freshly minted token that revoked the last.

First visit (token minted):



Later visit (token already issued, kept live):



After clicking "Get a new token" (a different token; the old one is revoked):

## Prior art

_not recorded_
