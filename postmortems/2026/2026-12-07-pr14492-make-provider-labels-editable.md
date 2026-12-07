---
pr: 14492
title: "fix(email): make provider labels editable"
date: 2026-12-07
area: "email"
crates:
  - "web"
  - "email"
  - "email_api_client"
  - "gmail_client"
  - "email_service"
  - "agent_harness_service"
  - "agent_session"
  - "sdk"
paths:
  - ".sqlx/query-267d99aae4558550b18757cb9047358a511e9f54bf9938a10ba6bb0bdcbe578f.json"
  - ".sqlx/query-4966582b92cb7e4696d5d557bef2da5664238f8997149f5f1f5bcaf5eff746b4.json"
  - ".sqlx/query-633d9cff3586e5991680b26dcef25a08f5b2ad5dd9ffb2a3214e00c1d4aef508.json"
  - ".sqlx/query-68660ab20c5394cb1f372a16863fbc177e119ada63c77d318d4221ff3fbe474a.json"
  - ".sqlx/query-88e7d98937897dba2ede649dbf573f88be1be5e314c9934a41acc8fc5c9a5492.json"
  - ".sqlx/query-a520b10b37683817712c5bb8414b1e5ea21cd48003c27398aaf5af27eb64c8f3.json"
  - ".sqlx/query-d075a319bbe0c3a1a137d61bf791b09661603f3ffd5f22600750e8cf3e46e2f7.json"
  - ".sqlx/query-d44af9dca44750424121be9f9cbe76e024fb085e1daaa15670476839a09216fa.json"
  - ".sqlx/query-ea978c598844343167ca9c546b4802498de4967e713007dd163ab44d7245e3af.json"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-email/views/email-thread-parts.tsx"
  - "apps/web/src/features/block-email/views/mobile/email-thread.tsx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/browser-test/sidebar-labels.browser.e2e.ts"
  - "apps/web/src/features/email-view/browser-test/sidebar-labels.tsx"
  - "apps/web/src/features/email-view/components/EmailLabelManager.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebarLabels.tsx"
  - "apps/web/src/features/email-view/email-labels.tsx"
  - "apps/web/src/features/email-view/views/email-labels-section.tsx"
  - "apps/web/src/lib/i18n/locales/en/email-views.ts"
  - "apps/web/src/lib/queries/email/keys.ts"
  - "apps/web/src/lib/queries/email/label-mutations.ts"
  - "apps/web/src/lib/queries/email/labels.ts"
  - "apps/web/src/lib/queries/email/nested-labels.test.ts"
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
  - "crates/ai/sessions/agent_session/AGENTS.md"
  - "crates/clients/vendors/gmail_client/AGENTS.md"
  - "crates/clients/vendors/gmail_client/src/labels.rs"
  - "crates/clients/vendors/gmail_client/src/labels/test.rs"
  - "crates/clients/vendors/gmail_client/src/lib.rs"
  - "crates/email/email/AGENTS.md"
  - "crates/email/email/core/src/mailbox.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/fakes.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/labels.rs"
  - "crates/email/email/core/src/mailbox/label_rename.rs"
  - "crates/email/email/outbound/AGENTS.md"
  - "crates/email/email/outbound/src/mailbox_pg.rs"
  - "crates/email/email/outbound/src/mailbox_pg/label_refresh.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settings.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settings/test.rs"
  - "crates/email/email_api_client/AGENTS.md"
  - "crates/email/email_api_client/core/src/models/operation.rs"
  - "crates/email/email_api_client/core/src/ports.rs"
  - "crates/email/email_api_client/core/src/service/labels.rs"
  - "crates/email/email_api_client/core/src/service/labels/test.rs"
  - "crates/email/email_api_client/outbound/src/gmail/labels.rs"
  - "crates/macro_db/macro_db_client/migrations/20261207192232_email_label_rename_work.sql"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "crates/testing/email_e2e/coverage/waivers.toml"
  - "crates/testing/email_e2e/tests/journey_organise.rs"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email-backend.md"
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
  - "postmortems/2026/2026-12-07-pr14492-make-provider-labels-editable.md"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/email_service/AGENTS.md"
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
severity: user-facing
source: written
---

# fix(email): make provider labels editable

[#14492](https://github.com/macro-inc/macro/pull/14492), opened 2026-12-07.

## Symptom

Mail showed provider labels in the sidebar and email threads without controls to apply, remove, create, rename, or delete them.

## Root cause

The label display work consumed the stored catalog but exposed no management entry point. Create, delete, and assignment already had mailbox-scoped APIs; renaming had no provider adapter, endpoint, or SDK operation.

## Fix

Add an inbox-scoped manager to the sidebar and email More menu, using existing create/delete/assignment commands. Add Gmail name-only renaming with a fresh provider read, durable refresh/reindex work, and update-only publication under the mailbox authorization lock. Publish the catalog immediately and resume 1,000-message reindex pages without incoming mail. Keep provider acceptance distinct from deferred catalog synchronization. Retain Outlook's immutable-name constraint.

## How it was found

A missing-controls report led to tracing the sidebar, thread actions, provider adapters, and existing mailbox commands. Review also caught an uninstalled optimistic queue context and an empty-thread Retry request, deferred publication that could stall an idle inbox, and offline label intent before shipping.

## Prevention

Browser regressions exercise inbox isolation, create/rename/delete, failed-save retention, cold-cache thread assignment/removal, provider restrictions, relative queued assignment, cache deletion fencing, and sidebar Retry on desktop and phone fixtures. Domain and database regressions cover revoked access, changed generations, pending/completed deletion, provider failure, stable label IDs, and idle-inbox recovery, revision fencing, queue failures, and 1,000-message reindex pages. Native client tests check the name-only PATCH. A trace regression connects delayed refresh and reindex turns to the initiating request.

## Prior art

- [#11288](https://github.com/macro-inc/macro/pull/11288): Outlook category changes use mailbox commands.
- [#6349](https://github.com/macro-inc/macro/pull/6349): scope label writes to the thread's inbox.
- [#12043](https://github.com/macro-inc/macro/pull/12043): show labels only to inbox owners and managers.
- [#13423](https://github.com/macro-inc/macro/pull/13423): finish accepted email mutations after client disconnects.
- [#8778](https://github.com/macro-inc/macro/pull/8778): preserve pending provider label writes during sync.
- [#13731](https://github.com/macro-inc/macro/pull/13731): read the stored label catalog without spending provider quota.
- [#7461](https://github.com/macro-inc/macro/pull/7461): Outlook category names are immutable.
