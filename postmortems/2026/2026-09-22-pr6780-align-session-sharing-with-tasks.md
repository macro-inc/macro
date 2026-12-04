---
pr: 6780
title: "fix(agents): align session sharing with tasks"
date: 2026-09-22
area: "agents"
crates:
  - "agent_harness_service"
  - "agent_session"
  - "channels"
  - "entity_access"
  - "entity_access_db_utils"
  - "macro_db_client"
  - "sdk"
  - "share_permission_db_utils"
  - "web"
paths:
  - ".sqlx/query-08099d03d67a7546f8b64bd35a9d33a328cd502da43df681d0f875017f4454b3.json"
  - ".sqlx/query-1edf28fd90647dd3866022069d81e713044bf23dbecfb2bbba03c5f753d261d5.json"
  - ".sqlx/query-2feb4077df8f55d8a26d4a05c29db63430a228378a4251a3c304dc56f2f5fd75.json"
  - ".sqlx/query-345204da35a24b117169cc4d9634134e937be04811f9131bacac90f33048954c.json"
  - ".sqlx/query-3be9d6b028e1e403360eb3a5b7efb90db68325a3e4105fc4e3ad32283b96a56c.json"
  - ".sqlx/query-43d36c997fba93604673047e1b20134f434a08c57491fe853ace520bbc9fbfcb.json"
  - ".sqlx/query-508a50a7db2d19d805bc46358de074c88e8fd976dbcae90ebfc18fae8d2f1bc9.json"
  - ".sqlx/query-70f39a90ce043a272b3b6a16163da542f73447047593e7ed35b2f9145d012ff7.json"
  - ".sqlx/query-7b30d6496b8bf268e37b21a75a8ea8b526efa8ae9e807e6f921b15987ee98755.json"
  - ".sqlx/query-815b092e4d0ebf123f0a912b16c390d5ad8cdc9fe9f65853e5dfdc06a28ea725.json"
  - ".sqlx/query-a464a5dd3b8f0149e9bf0daf1da30a84a7f01438235e353a9b2fdcd0f90b8ab3.json"
  - ".sqlx/query-aa2042782493298aa7a1ad09179de7b94288f5c667e1df8d6e21a3a739b19dc8.json"
  - ".sqlx/query-aafcf206e3b09e46234ea9677c5b962ca9f34fbc359f44da5b490499b289d25b.json"
  - ".sqlx/query-bae0d700dfb2eab6bb9c94fafaca8b4d9ba83c3de0ff84609c252ac30d19b3ea.json"
  - ".sqlx/query-d1cd1371be8624aaf8a07be1b728dbac1856beea446e4ee099ff6d8262f6befd.json"
  - ".sqlx/query-d41ddfbac9ee4f0aa4bd6f29c8b06b65eb1447587a1bc0063a4ad6166108f8f9.json"
  - ".sqlx/query-dd6f9906f208dc2ef01da6cacae56264e30129ae8e309da34f7a1ad0a6b20e38.json"
  - ".sqlx/query-e825b6fb917af9a01cc80f8192d3e1e2ce5ad8fd2deb117b6367928dc1257d83.json"
  - "Cargo.lock"
  - "apps/web/src/components/app/ResponsiveBlockToolbar.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/agent-changes/agent-changes.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/component/AgentSplitHeader.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.test.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/core/component/TopBar/linkShare.test.ts"
  - "apps/web/src/lib/core/component/TopBar/linkShare.ts"
  - "apps/web/src/lib/queries/agent-session/share-permissions.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/accessLevel.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/channelSharePermission.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/linkShare.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/sharePermissionV2.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/sharePermissionV2ChannelSharePermissions.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/sharePermissionV2LinkShare.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/sharePermissionV2LinkShareAccessLevel.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/sharePermissionV2TeamShareAccessLevel.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateChannelSharePermission.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateChannelSharePermissionAccessLevel.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateOperation.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateSharePermissionRequestV2.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateSharePermissionRequestV2ChannelSharePermissions.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateSharePermissionRequestV2LinkShare.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateSharePermissionRequestV2LinkShareAccessLevel.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/updateSharePermissionRequestV2TeamShareAccessLevel.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_session/Cargo.toml"
  - "crates/agent_session/src/domain/audience.rs"
  - "crates/agent_session/src/domain/error.rs"
  - "crates/agent_session/src/domain/mod.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/sharing.rs"
  - "crates/agent_session/src/domain/sharing/test.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/sharing.rs"
  - "crates/agent_session/src/inbound/axum_router/test/read.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/sharing.rs"
  - "crates/agent_session/src/outbound/postgres/sharing/test.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/channels/src/domain/reference_sharing.rs"
  - "crates/channels/src/domain/reference_sharing/test.rs"
  - "crates/channels/src/outbound/pg_channel_reference_share_permissions.rs"
  - "crates/channels/src/outbound/pg_channel_reference_share_permissions/test.rs"
  - "crates/entity_access/fixtures/agent_session_sharing.sql"
  - "crates/entity_access/src/inbound/axum_extractors/agent_session.rs"
  - "crates/entity_access/src/inbound/axum_extractors/agent_session/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/agent_session_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/agent_session_access/test.rs"
  - "crates/entity_access_db_utils/src/channel_share.rs"
  - "crates/entity_access_db_utils/src/lib.rs"
  - "crates/macro_db_client/migrations/20260922144230_agent_session_sharing.sql"
  - "crates/share_permission_db_utils/fixtures/team_share.sql"
  - "crates/share_permission_db_utils/src/team_share.rs"
  - "crates/share_permission_db_utils/src/team_share/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "packages/sdk/generated/agent-harness/index.ts"
  - "packages/sdk/generated/agent-harness/sdk.gen.ts"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/agent_harness_service/src/api.rs"
  - "services/agent_harness_service/src/api/swagger.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(agents): align session sharing with tasks

[#6780](https://github.com/macro-inc/macro/pull/6780), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

Agent session access lacked the task-style sharing settings flow, and agent controls did not consistently consume the session's edit access.

## Fix

Add session sharing models, API, and persistence in `crates/agent_session/src/domain/sharing.rs` and the corresponding router and repository. Pass feature-owned permissions into the toolbar, and gate session editing and queue actions on `canEdit`.

## How it was found

_not recorded_

## Prevention

`agent_session/src/domain/sharing/test.rs` tests grant validation and owner checks. `agent_session/src/outbound/postgres/sharing/test.rs` covers link and channel grant persistence, and `block-agent/component/AgentComposer.test.tsx` covers composer access behavior.

## Prior art

None found.
