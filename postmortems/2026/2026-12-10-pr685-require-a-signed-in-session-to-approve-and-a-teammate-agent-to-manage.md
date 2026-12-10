---
pr: 685
title: "fix(account-manager): require a signed-in session to approve and a teammate agent to manage"
date: 2026-12-10
area: "account-manager"
crates:
  - "account_manager"
  - "macro_authorization"
  - "document_storage_service"
  - "apps/web"
  - "sdk"
  - "teammate"
paths:
  - "Cargo.lock"
  - "apps/web/src/features/account-manager/account-manager-card-frame.tsx"
  - "apps/web/src/features/account-manager/account-manager-card.test.tsx"
  - "apps/web/src/features/account-manager/account-manager-card.tsx"
  - "apps/web/src/lib/i18n/locales/en/account-manager.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/accounts/account_manager/AGENTS.md"
  - "crates/accounts/account_manager/core/src/models.rs"
  - "crates/accounts/account_manager/core/src/ports.rs"
  - "crates/accounts/account_manager/core/src/service.rs"
  - "crates/accounts/account_manager/core/src/service/test.rs"
  - "crates/accounts/account_manager/inbound/Cargo.toml"
  - "crates/accounts/account_manager/inbound/src/axum_router.rs"
  - "crates/accounts/account_manager/inbound/src/axum_router/test.rs"
  - "crates/accounts/account_manager/outbound/src/pg_account_manager_repo.rs"
  - "crates/accounts/account_manager/outbound/src/pg_account_manager_repo/test.rs"
  - "crates/platform/auth/macro_authorization/AGENTS.md"
  - "crates/platform/auth/macro_authorization/outbound/src/pg_user_api_key_authorization.rs"
  - "crates/platform/auth/macro_authorization/outbound/src/pg_user_api_key_authorization/test.rs"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/account-managers/grant.ts"
  - "packages/sdk/src/entities/account-managers/namespace.ts"
  - "packages/teammate/behavior/capabilities/account-manager/guidance.md"
  - "packages/teammate/behavior/capabilities/account-manager/prompt.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "services/document_storage_service/src/api/swagger.rs"
  - "postmortems/2026/2026-12-10-pr685-require-a-signed-in-session-to-approve-and-a-teammate-agent-to-manage.md"
severity: user-facing
source: written
---

# fix(account-manager): require a signed-in session to approve and a teammate agent to manage

[#685](https://github.com/macro-inc/macro-internal/pull/685).

## Symptom

No incident. A person's own API key or an unattributed API JWT could approve a
manager for their account, and any agent-flagged account, which anyone can sign
up and name, could send a manager request to any person.

## Root cause

The person-only guard on asking and approving was `is_program_run`, which only
looks at program attribution, so every non-program credential kind passed.
`AccountManagerServiceImpl::request` checked only that the manager was an
agent account, not that it belonged to the person's team.

## Fix

The person's side (asking to be managed, approving) requires their own
session (`CallerSignIn::PersonalSession`). Request, approval and claim require
the agent to be the `team_agents` teammate of a team the person is on;
`find_key_owner` stops resolving a manager key when that stops being true, and
the next read, approval or claim revokes the grant. The card and approve dialog
show the agent's address, team and creator.

## How it was found

Code reading in an internal security review of account managers.

## Prevention

Core unit tests per credential kind and team state, inbound tests that a
session, the person's API key, an API JWT and a manager key each reach the
service as what they are, and `sqlx::test` cases for the team query and the
credential lookup.

## Prior art

- #11027: refused programs on request, approve and claim; this extends it to
  every non-session credential.
- #10941: person-only routes need a test for each credential kind.
- #12928: a teammate's credentials must end when it leaves its team.
