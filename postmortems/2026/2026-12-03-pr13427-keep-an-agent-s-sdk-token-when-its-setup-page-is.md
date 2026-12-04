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
source: enriched
---

# fix(auth): keep an agent's SDK token when its setup page is opened again

[#13427](https://github.com/macro-inc/macro/pull/13427), merged 2026-12-03.

## Symptom

Reopening unfinished agent setup could silently invalidate a previously saved SDK token and cause later SDK calls to return 401.

## Root cause

`POST /user/agent_setup` replaced the token every time the setup page invoked it.

## Fix

Agent setup creates a token only when none has been issued, unless the caller explicitly requests rotation. The setup page displays an already-issued state and a separate new-token action.

## How it was found

Production traces showed the first token working, another setup request on app reopen, and later unauthorized SDK calls.

## Prevention

`agent-setup-markdown.test.ts`, `user_api_key/src/domain/service/test.rs`, and `outbound/pg_user_api_keys_repo/tests.rs` cover issued-state handling and token persistence.

## Prior art

None found.
