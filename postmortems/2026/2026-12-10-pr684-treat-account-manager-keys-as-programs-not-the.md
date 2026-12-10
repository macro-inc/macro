---
pr: 684
title: "fix(auth): treat account-manager keys as programs, not the person"
date: 2026-12-10
area: "auth"
crates:
  - "macro_authorization"
  - "call"
  - "teams"
  - "bots"
  - "scheduled_action"
  - "agent_harness"
  - "agent_code_mode"
  - "email_service"
  - "document_storage_service"
  - "teammate"
paths:
  - "crates/accounts/account_manager/AGENTS.md"
  - "crates/accounts/teams/inbound/src/axum_router/test.rs"
  - "crates/ai/cloud_agents/bots/inbound/src/channel_webhook_router/tests.rs"
  - "crates/ai/code_mode/agent_code_mode/inbound/src/axum_router/test.rs"
  - "crates/ai/routines/scheduled_action/inbound/src/axum_router/test.rs"
  - "crates/ai/sessions/agent_harness/inbound/src/tool_approvals/test.rs"
  - "crates/comms/call/inbound/src/axum_router.rs"
  - "crates/comms/call/inbound/src/axum_router/test.rs"
  - "crates/platform/auth/macro_authorization/AGENTS.md"
  - "crates/platform/auth/macro_authorization/core/src/models.rs"
  - "crates/platform/auth/macro_authorization/core/src/models/test.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/program.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/program/test.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/program_json.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/program_json/test.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/user_api_key.rs"
  - "packages/teammate/behavior/capabilities/account-manager/guidance.md"
  - "packages/teammate/behavior/capabilities/account-manager/prompt.md"
  - "packages/teammate/behavior/prompt/test/__snapshots__/prompts.test.ts.snap"
  - "services/document_storage_service/src/api.rs"
  - "services/document_storage_service/src/api/program_layers_test.rs"
  - "services/email_service/src/api/sign_in_email_test.rs"
  - "postmortems/2026/2026-12-10-pr684-treat-account-manager-keys-as-programs-not-the.md"
severity: user-facing
source: written
---

# fix(auth): treat account-manager keys as programs, not the person

[#684](https://github.com/macro-inc/macro-internal/pull/684).

## Symptom

An account manager's `mak_` key, held by another account's agent, passed every
"only a person may decide" guard (tool-call approvals, review decisions,
owner-identity routines, team membership, bot and call token mints) and read
Macro sign-in emails unredacted, so it could read a sign-in code from the
person's synced inbox.

## Root cause

`MacroUserAuthentication::attribution()` looked only at signed claims
(`agent_id`, `routine_id`, `artifact_id`). A manager key carries none, so it
was `Person`. `request_is_program` read only JWT claims and never looked at a
user API key, and a person's own key and a manager's share the `mak_` prefix.

## Fix

A `CredentialAttribution::AccountManager` variant, returned for
`CredentialOrigin::AccountManager` before any claim, counted by both
`is_program_run` and `is_agent_run`. `request_is_program` resolves a user API
key and keeps the answer on the request for the route's own authorization.
The teammate's managed-account guidance now quotes the person's approval on
confirmed sends.

## How it was found

Code reading in an internal security review of account managers.

## Prevention

Tests with a manager credential on each guard and on both redaction layers;
the new enum variant makes every future exhaustive match decide on it.

## Prior art

- #10941 (2026-11-16): routine-signed tokens passed person-only routes; same
  class, fixed by adding `Routine` attribution. Lesson: a new credential kind
  must land in `attribution()`, not in each guard.
- #10987 (2026-11-17): call tokens refused to a program by its signed claims.
- #11000 (2026-11-17): Macro API token mint refused to an agent's program.
