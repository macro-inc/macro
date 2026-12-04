---
pr: 13040
title: "fix(team-agents): record a removed teammate's account as deactivated, and its DM says Removed"
date: 2026-12-02
area: "team-agents"
crates:
  - "authentication_service"
  - "macro_db_client"
  - "model"
  - "model_user"
  - "sdk"
  - "team_agents"
  - "web"
paths:
  - ".sqlx/query-1851e902ea8b5ad42b16d9e5d790ed912b2f9c430fd7cb5f86a58c26c8a21885.json"
  - ".sqlx/query-1c955d3be2d22f8c2df5883bb6f30c4b2817e902e12653d8bc69559f4210ff3c.json"
  - ".sqlx/query-325ac328475f1837a18f2be448159b73ad21275efed2e7b6a5f989dda82e7cd7.json"
  - ".sqlx/query-4ed326fd1df979ea83c0554dadde740762d862b22a4a6b000f275e021cacc45a.json"
  - ".sqlx/query-539bb7d38306403500d491032be39fb9e5dc41cc2e166f7fa4150a0a78223073.json"
  - ".sqlx/query-861dc85bf3f562a9fd21bb35831e887e8881cfc089ba9a569a603df0035510b0.json"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/features/settings/views/team-agent-dm-status.test.tsx"
  - "apps/web/src/features/settings/views/team-agent-dm-status.tsx"
  - "apps/web/src/lib/core/user/displayName.ts"
  - "apps/web/src/lib/core/user/index.ts"
  - "apps/web/src/lib/core/user/types.ts"
  - "apps/web/src/lib/i18n/locales/en/team-agents.ts"
  - "apps/web/src/lib/queries/auth/user-name-cache.ts"
  - "apps/web/src/lib/queries/team-agents/team-agents.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/accountStatus.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/userName.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/macro_db_client/migrations/20261202121641_user_deactivated_at.sql"
  - "crates/macro_db_client/src/user/get_user_name.rs"
  - "crates/macro_db_client/src/user/get_user_name/names_with_email.sql"
  - "crates/macro_db_client/src/user/get_user_name/tests.rs"
  - "crates/model/src/user/mod.rs"
  - "crates/model_user/src/lib.rs"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/ports.rs"
  - "crates/team_agents/src/inbound/axum_router.rs"
  - "crates/team_agents/src/outbound/pg_team_agents_repo.rs"
  - "crates/team_agents/src/outbound/pg_team_agents_repo/test.rs"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/auth/index.ts"
  - "packages/sdk/generated/auth/sdk.gen.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/src/api/swagger.rs"
severity: user-facing
source: enriched
---

# fix(team-agents): record a removed teammate's account as deactivated, and its DM says Removed

[#13040](https://github.com/macro-inc/macro/pull/13040), merged 2026-12-02.

## Symptom

Removing an agent teammate could leave its DM silently accepting unanswered messages, and the confirmation did not explain which resources and shared work would remain.

## Root cause

The removal path deleted the teammate seat without persisting deactivation for the account or exposing it to the client.

## Fix

Set `User.deactivatedAt` when removing a seat and return typed account status through the name APIs. Surface Removed in the DM and clarify cleanup in the confirmation.

## How it was found

The teammate removal QA pass identified the incorrect copy and missing DM state.

## Prevention

Cover persisted removal and DM display in `crates/team_agents/src/outbound/pg_team_agents_repo/test.rs` and `features/settings/views/team-agent-dm-status.test.tsx`.

## Prior art

None found.
