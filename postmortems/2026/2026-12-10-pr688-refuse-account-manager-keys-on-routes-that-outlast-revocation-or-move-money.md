---
pr: 688
title: "fix(auth): refuse account-manager keys on routes that outlast revocation or move money"
date: 2026-12-10
area: "auth"
crates:
  - "access_requests_inbound"
  - "agent_harness_service"
  - "agent_session_inbound"
  - "ai_billing_inbound"
  - "ai_chat_inbound"
  - "authentication_service"
  - "bots_inbound"
  - "call_inbound"
  - "complete_graph"
  - "connection_gateway_service"
  - "connectors_inbound"
  - "database_webhooks_inbound"
  - "databases_inbound"
  - "document_storage_service"
  - "documents_inbound"
  - "entity_mutation_core"
  - "event_stream_inbound"
  - "folder_inbound"
  - "forms_inbound"
  - "graphql_entity_mutation"
  - "graphql_initiative"
  - "harnesses_inbound"
  - "hosted_runtimes_inbound"
  - "macro_authorization_core"
  - "macro_authorization_inbound"
  - "notification_inbound"
  - "permissions_types"
  - "project_inbound"
  - "scheduled_action_core"
  - "scheduled_action_inbound"
  - "system_status_inbound"
  - "teammate"
  - "teams_inbound"
  - "webhook_inbound"
paths:
  - "Cargo.lock"
  - "crates/accounts/account_manager/AGENTS.md"
  - "crates/accounts/system_status/inbound/Cargo.toml"
  - "crates/accounts/system_status/inbound/src/axum_router/set_status.rs"
  - "crates/accounts/system_status/inbound/src/axum_router/test.rs"
  - "crates/accounts/teams/inbound/Cargo.toml"
  - "crates/accounts/teams/inbound/src/axum_router.rs"
  - "crates/accounts/teams/inbound/src/axum_router/delete_team.rs"
  - "crates/accounts/teams/inbound/src/axum_router/invite_link.rs"
  - "crates/accounts/teams/inbound/src/axum_router/invite_to_team.rs"
  - "crates/accounts/teams/inbound/src/axum_router/join_team.rs"
  - "crates/accounts/teams/inbound/src/axum_router/patch_team.rs"
  - "crates/accounts/teams/inbound/src/axum_router/patch_team_member_plan.rs"
  - "crates/accounts/teams/inbound/src/axum_router/remove_user_from_team.rs"
  - "crates/accounts/teams/inbound/src/axum_router/test.rs"
  - "crates/accounts/teams/inbound/src/axum_router/toggle_auto_join_domain.rs"
  - "crates/accounts/teams/inbound/src/axum_router/toggle_non_admin_invites.rs"
  - "crates/ai/cloud_agents/bots/inbound/Cargo.toml"
  - "crates/ai/cloud_agents/bots/inbound/src/axum_router.rs"
  - "crates/ai/cloud_agents/bots/inbound/src/channel_webhook_router.rs"
  - "crates/ai/cloud_agents/bots/inbound/src/channel_webhook_router/tests.rs"
  - "crates/ai/cloud_agents/harnesses/inbound/Cargo.toml"
  - "crates/ai/cloud_agents/harnesses/inbound/src/axum_router.rs"
  - "crates/ai/cloud_agents/harnesses/inbound/src/axum_router/test.rs"
  - "crates/ai/routines/scheduled_action/core/src/models.rs"
  - "crates/ai/routines/scheduled_action/core/src/service.rs"
  - "crates/ai/routines/scheduled_action/core/src/service/test.rs"
  - "crates/ai/routines/scheduled_action/inbound/src/axum_router.rs"
  - "crates/ai/routines/scheduled_action/inbound/src/axum_router/test.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/sharing.rs"
  - "crates/ai/teammates/hosted_runtimes/inbound/src/axum_router.rs"
  - "crates/ai/teammates/hosted_runtimes/inbound/src/axum_router/test.rs"
  - "crates/billing/ai_billing/inbound/Cargo.toml"
  - "crates/billing/ai_billing/inbound/src/axum_router.rs"
  - "crates/billing/ai_billing/inbound/src/axum_router/test.rs"
  - "crates/comms/ai_chat/inbound/src/http/router.rs"
  - "crates/comms/ai_chat/inbound/src/test.rs"
  - "crates/comms/call/inbound/src/axum_router.rs"
  - "crates/comms/call/inbound/src/axum_router/test.rs"
  - "crates/databases/database_webhooks/inbound/Cargo.toml"
  - "crates/databases/database_webhooks/inbound/src/axum_router.rs"
  - "crates/databases/database_webhooks/inbound/src/axum_router/test.rs"
  - "crates/databases/databases/inbound/src/axum_router/sharing.rs"
  - "crates/databases/forms/inbound/src/axum_router/sharing.rs"
  - "crates/documents/documents/inbound/src/axum_router/edit_document.rs"
  - "crates/documents/documents/inbound/src/axum_router/tests.rs"
  - "crates/entities/access/access_requests/inbound/Cargo.toml"
  - "crates/entities/access/access_requests/inbound/src/axum_router.rs"
  - "crates/entities/access/access_requests/inbound/src/axum_router/test.rs"
  - "crates/entities/entity_mutation/core/src/models.rs"
  - "crates/graphql/complete_graph/src/schema/test/appearance_effects.rs"
  - "crates/graphql/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/graphql/graphql_entity_mutation/src/mutations.rs"
  - "crates/graphql/graphql_entity_mutation/src/mutations/test.rs"
  - "crates/graphql/graphql_initiative/Cargo.toml"
  - "crates/graphql/graphql_initiative/src/mutation.rs"
  - "crates/integrations/connectors/inbound/src/axum_router.rs"
  - "crates/integrations/connectors/inbound/src/axum_router/test.rs"
  - "crates/integrations/connectors/inbound/src/test_support.rs"
  - "crates/integrations/webhook/inbound/src/axum_router.rs"
  - "crates/integrations/webhook/inbound/src/axum_router/test.rs"
  - "crates/notifications/notification/inbound/src/http/device.rs"
  - "crates/notifications/notification/inbound/src/http/test.rs"
  - "crates/platform/auth/macro_authorization/AGENTS.md"
  - "crates/platform/auth/macro_authorization/core/src/models.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/policy.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/test.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/lib.rs"
  - "crates/platform/events/event_stream/inbound/src/stream_router/test.rs"
  - "crates/projects/folder/inbound/src/axum_router/delete_project.rs"
  - "crates/projects/folder/inbound/src/axum_router/edit_project.rs"
  - "crates/projects/project/inbound/src/axum_router/delete.rs"
  - "crates/projects/project/inbound/src/axum_router/test.rs"
  - "crates/projects/project/inbound/src/axum_router/update.rs"
  - "crates/types/models/permissions_types/src/share_permission.rs"
  - "crates/types/models/permissions_types/src/share_permission/test.rs"
  - "packages/teammate/behavior/capabilities/account-manager/guidance.md"
  - "packages/teammate/behavior/capabilities/account-manager/prompt.md"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/computers/claude.rs"
  - "services/agent_harness_service/src/computers/claude/test.rs"
  - "services/agent_harness_service/src/scheduling/in_process.rs"
  - "services/authentication_service/src/api/user/stripe/change_plan.rs"
  - "services/authentication_service/src/api/user/stripe/create_checkout_session_v2.rs"
  - "services/authentication_service/src/api/user/stripe/create_portal_session.rs"
  - "services/connection_gateway_service/src/api/connection.rs"
  - "services/connection_gateway_service/src/api/connection/revocation_test.rs"
  - "services/document_storage_service/src/api/documents/delete_document.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/api/graphql_soup/stream.rs"
  - "services/document_storage_service/src/api/threads/edit_thread.rs"
  - "services/document_storage_service/src/service/entity_mutation/project_contents/test.rs"
  - "postmortems/2026/2026-12-10-pr688-refuse-account-manager-keys-on-routes-that-outlast-revocation-or-move-money.md"
severity: user-facing
source: written
---

# fix(auth): refuse account-manager keys on routes that outlast revocation or move money

[#688](https://github.com/macro-inc/macro-internal/pull/688).

## Symptom

An account manager's key could create webhooks, public links, access grants, team invites and role changes, push devices, connectors, bots and owner routines that kept working after the person revoked the manager, and could buy credits, change plans and delete for good. A manager's open connection-gateway socket stayed open after revocation.

## Root cause

`macro_authorization` refused a manager's credential (`CredentialOrigin::AccountManager`) only under the opt-in `AccountHolderOrInternal` policy. Every other policy, and every entity-access extractor (which authenticates with `AnyPrincipal`), served it as the person, and the remaining guards (`is_program_run`, role checks) never look at the credential's origin. The gateway authenticated a socket once, at upgrade.

## Fix

`NotAccountManager<P>` wraps a policy and refuses a manager key with 403; `refuse_account_manager` and `refuse_account_manager_principal` do the same behind domain extractors. The routes in the review's list use them, GraphQL's share-policy and permanent-delete mutations read a new `EntityMutationActor::account_manager`, and a manager's gateway socket re-runs its key every minute and closes once it stops authenticating. Event streams already re-validated every credential every minute.

## How it was found

An internal security review of account managers, by reading the routes.

## Prevention

A 403 test per area with a manager key beside a passing test for the person, a test that a manager's event stream fails its check after revocation, and one that the gateway watcher closes the socket. The default is still open for new routes: the `macro_authorization` guide says to wrap such routes in `NotAccountManager`, and flipping the default with a repository check is the follow-up.

## Prior art

- [#10941](https://github.com/macro-inc/macro/pull/10941): routine-signed tokens passed person-only routes; the fix was a per-route sweep on the credential's attribution.
- [#10957](https://github.com/macro-inc/macro/pull/10957): refuse minting bot tokens and API keys to programs before returning anything.
- [#11027](https://github.com/macro-inc/macro/pull/11027): account-manager request, approve and claim refused programs; refusals cover only actions that create lasting authority.
