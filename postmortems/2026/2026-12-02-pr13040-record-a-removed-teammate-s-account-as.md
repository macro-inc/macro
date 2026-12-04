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
source: backfilled
---

# fix(team-agents): record a removed teammate's account as deactivated, and its DM says Removed

[#13040](https://github.com/macro-inc/macro/pull/13040), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

From the teammates QA plan (removal):

- The remove confirm said "Its computer and files are deleted", but removing a teammate deactivates its account and keeps what it shared (decisions register 12-01, MACRO-7107).
- After removal the DM went quiet: nothing told the viewer the teammate was gone, and new messages went unanswered with no word. The server didn't record the deactivation anywhere: removal only deleted the `team_agents` seat.

## Fix

- **Copy:** "Its computer, mailbox and workspace are deleted, and its connected apps are disconnected. What it shared stays. This can't be undone."
- **Deactivation is recorded:** a new nullable `"User"."deactivatedAt"`. `remove_seat` deletes the seat and sets it in one statement (a repeat keeps the first time), so every removal path (remove, finish removal, undo invite) deactivates the account.
- **The names APIs say so, typed:** `UserName` gains `status: AccountStatus` (`active` | `deactivated`, serde default `active`) from `get_name`, `get_names` and `get_names_with_email`. The auth OpenAPI, the web client and `packages/sdk` (`specs/auth.json`, `generated/auth`) are regenerated.
- **Web:** the name cache keeps `status` (an unknown value reads as active and keeps the name); `isDeactivatedAccount(id)`. The DM header shows a **Removed** chip and, above the composer, "This agent was removed from the team. It won't answer messages here.", from `status = deactivated` alone. Removing a teammate re-reads its name, so its DM says Removed at once.
- Docs: `docs/agent-guide/settings.md`, `crates/team_agents/AGENTS.md`, the `DELETE /team_agents/{id}` route doc.

## How it was found

_not recorded_

## Prevention

- team_agents: removal sets `deactivatedAt` and keeps the account, its document and its team share (95 pass).
- macro_db_client: a deactivated account reads `deactivated` and others `active` from `get_user_names` and `get_user_names_with_email`.
- Web: `team-agent-dm-status.test.tsx` (removed shows chip and banner with no Retry; missing-but-active and running show nothing); vitest settings, auth queries and user 665 pass.
- Browser: the team-agents fixture's new "a DM with a removed agent teammate says it was removed" passes on desktop and phone. Screenshots: desktop and phone `dm-removed`.
- Pre-existing on main, not from this PR: clippy errors in `crates/macro_db_client/tests/normalize_macro_bot_mention_ids.rs`; 18 web type errors in untouched files.

## Prior art

_not recorded_
