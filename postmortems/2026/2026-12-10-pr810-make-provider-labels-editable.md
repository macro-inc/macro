---
pr: 810
title: "fix(email): make provider labels editable"
date: 2026-12-10
area: "email"
crates:
  - "web"
  - "email"
  - "email_api_client"
  - "gmail_client"
  - "email_service"
  - "email_e2e"
  - "agent_harness_service"
  - "sdk"
  - "sdk-mcp"
paths:
  - ".sqlx/query-0212d4de86654b0df5e100488be953e7636d682a48219bd2778abb64a4a3b0da.json"
  - ".sqlx/query-68660ab20c5394cb1f372a16863fbc177e119ada63c77d318d4221ff3fbe474a.json"
  - ".sqlx/query-8f8a62f8403ab9169f0e1d3cc5fc6073c04a91090b1e9ddb2069503972cc9e09.json"
  - ".sqlx/query-a2adc7afa7a508837b38891ce4ba8073b20f44e664f5a0fc1b6b85b50aec03d4.json"
  - ".sqlx/query-a520b10b37683817712c5bb8414b1e5ea21cd48003c27398aaf5af27eb64c8f3.json"
  - ".sqlx/query-c5a26746dcefd8a437cd99c03ea509c1d48744dfa1d5e0741b007d34e5d67d3a.json"
  - ".sqlx/query-ea978c598844343167ca9c546b4802498de4967e713007dd163ab44d7245e3af.json"
  - ".sqlx/query-f24db956ea4b8c424cbd6c5f5f6207c96158de2a385bf2d7a3ae9a526d688ab4.json"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-email/views/email-thread-parts.tsx"
  - "apps/web/src/features/block-email/views/mobile/email-thread.tsx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailLabelManager.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebarLabels.tsx"
  - "apps/web/src/features/email-view/email-labels.tsx"
  - "apps/web/src/features/email-view/label-name.test.ts"
  - "apps/web/src/features/email-view/label-name.ts"
  - "apps/web/src/features/email-view/views/email-labels-section.tsx"
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/i18n/locales/en/email-views.ts"
  - "apps/web/src/lib/queries/email/keys.ts"
  - "apps/web/src/lib/queries/email/label-mutations.ts"
  - "apps/web/src/lib/queries/email/labels.ts"
  - "apps/web/src/lib/queries/email/nested-labels.test.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/thread-labels.ts"
  - "apps/web/src/lib/queries/mutation-coverage.test.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/renameLabelRequest.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/renameLabelResponse.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/graphql/email-thread-labels.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/network.ts"
  - "crates/clients/vendors/gmail_client/AGENTS.md"
  - "crates/clients/vendors/gmail_client/src/labels.rs"
  - "crates/clients/vendors/gmail_client/src/labels/test.rs"
  - "crates/clients/vendors/gmail_client/src/lib.rs"
  - "crates/email/email/core/src/mailbox.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/fakes.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/labels.rs"
  - "crates/email/email/core/src/mailbox/label_rename.rs"
  - "crates/email/email/outbound/AGENTS.md"
  - "crates/email/email/outbound/src/mailbox_pg.rs"
  - "crates/email/email/outbound/src/mailbox_pg/label_refresh.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settings.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settings/test.rs"
  - "crates/email/email_api_client/core/src/models/operation.rs"
  - "crates/email/email_api_client/core/src/ports.rs"
  - "crates/email/email_api_client/core/src/service/labels.rs"
  - "crates/email/email_api_client/core/src/service/labels/test.rs"
  - "crates/email/email_api_client/outbound/src/gmail/labels.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210212447_email_label_rename_work.sql"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "crates/testing/email_e2e/coverage/waivers.toml"
  - "crates/testing/email_e2e/src/macro_services.rs"
  - "crates/testing/email_e2e/tests/journey_organise.rs"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email-backend.md"
  - "feature-flags.json"
  - "packages/sdk-mcp/src/__snapshots__/kinds.snapshot.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/generated/email/index.ts"
  - "packages/sdk/generated/email/sdk.gen.ts"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/package.json"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/src/entities/email/label.ts"
  - "packages/sdk/src/utils/verbs.ts"
  - "packages/sdk/tests/email-draft-inbox.test.ts"
  - "postmortems/2026/2026-12-10-pr810-make-provider-labels-editable.md"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/email_service/src/api/context.rs"
  - "services/email_service/src/api/email/labels.rs"
  - "services/email_service/src/api/email/labels/rename.rs"
  - "services/email_service/src/api/swagger.rs"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/composition.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/composition/workers.rs"
  - "services/email_service/src/mailbox_sync_worker.rs"
  - "services/email_service/src/outbound.rs"
  - "services/email_service/src/outbound/email_api/gmail_gate.rs"
  - "services/email_service/src/outbound/label_rename.rs"
  - "services/email_service/src/outbound/label_rename/test.rs"
  - "services/email_service/src/outlook_flags.rs"
severity: user-facing
source: written
---

# fix(email): make provider labels editable

[#810](https://github.com/macro-inc/macro-internal/pull/810), opened 2026-12-10. Moved from macro-inc/macro#14492, opened 2026-12-07 and closed unmerged when the public repository's open PRs were cleaned up.

## Symptom

Mail showed provider labels in the sidebar and email threads without controls to apply, remove, create, rename, or delete them.

## Root cause

The label display work consumed the stored catalog but exposed no management entry point. Create, delete, and assignment already had mailbox-scoped APIs; renaming had no provider adapter, endpoint, or SDK operation.

## Fix

Add an inbox-scoped manager to the sidebar and the email's title menu, using the existing create/delete/assignment commands. Add Gmail name-only renaming with a fresh provider read, durable refresh/reindex work, and update-only publication under the mailbox authorization lock. Publish the catalog immediately and resume 1,000-message reindex pages without incoming mail. Keep provider acceptance distinct from deferred catalog synchronization. Retain Outlook's immutable-name constraint. The controls and the rename endpoint sit behind `enable-email-label-management` until a real Gmail and Outlook round trip passes on dev.

## How it was found

A missing-controls report led to tracing the sidebar, thread actions, provider adapters, and existing mailbox commands. Review also caught an uninstalled optimistic queue context and an empty-thread Retry request, deferred publication that could stall an idle inbox, and offline label intent before shipping. Re-review on the move caught refresh retries that never backed off and a refused publication that kept the inbox row locked until its dropped transaction rolled back.

## Prevention

Domain and database regressions cover revoked access, changed generations, pending/completed deletion, provider failure, stable label IDs, idle-inbox recovery, revision fencing, queue failures, retry backoff, and 1,000-message reindex pages. Native client tests check the name-only PATCH, and the email end-to-end label journey renames a Gmail label on the emulator and asserts Outlook's refusal. Catalog normalization tests run against real account state. A trace regression connects delayed refresh and reindex turns to the initiating request. The stubbed browser suite the original PR extended was removed from main, so the dialogs themselves are checked on dev.

## Prior art

- macro-inc/macro#11288: Outlook category changes use mailbox commands.
- macro-inc/macro#6349: scope label writes to the thread's inbox.
- macro-inc/macro#12043: show labels only to inbox owners and managers.
- macro-inc/macro#13423: finish accepted email mutations after client disconnects.
- macro-inc/macro#8778: preserve pending provider label writes during sync.
- macro-inc/macro#13731: read the stored label catalog without spending provider quota.
- macro-inc/macro#7461: Outlook category names are immutable.
