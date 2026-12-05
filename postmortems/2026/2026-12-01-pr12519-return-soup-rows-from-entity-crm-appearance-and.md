---
pr: 12519
title: "fix(soup): return Soup rows from entity, CRM, appearance and create mutations"
date: 2026-12-01
area: "soup"
crates:
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-236571b8b6d283d945bd663049208909657d6a4e8d687dfc3820a707f1315c30.json"
  - ".sqlx/query-44b4c399964242cce586701febc9fda9dc98f0e4d812de69b2e86b6601afb332.json"
  - ".sqlx/query-667dfb3f64dd972d2b52a6de69ff60e21b0a140d9d361d73d97185bad49f29bc.json"
  - ".sqlx/query-89d5c7edfb4a824f464304a8e7dce3e13a71e722998f488bf59dc1f38397bb07.json"
  - ".sqlx/query-df9ebd20927a6aa2eeaa6e7ddbbcf73116a9e033447d53948b8d21c0d9c89091.json"
  - "Cargo.lock"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/block-md/queries/create-document-with-tags.test.ts"
  - "apps/web/src/features/block-md/queries/create-document-with-tags.ts"
  - "apps/web/src/features/block-md/util/documentComposerProperties.test.ts"
  - "apps/web/src/features/block-md/util/documentComposerProperties.ts"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/archive/vite.config.ts"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-entry-access.test.ts"
  - "apps/web/src/features/crm/crm-search.ts"
  - "apps/web/src/features/crm/queries/companies.test.tsx"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/company-visibility.test.tsx"
  - "apps/web/src/features/crm/queries/contact-edit.test.ts"
  - "apps/web/src/features/crm/queries/contact-edit.ts"
  - "apps/web/src/features/crm/queries/contact-quick-access.test.ts"
  - "apps/web/src/features/crm/queries/contact-quick-access.ts"
  - "apps/web/src/features/crm/queries/contact-suggestions.ts"
  - "apps/web/src/features/crm/queries/contact-visibility.test.tsx"
  - "apps/web/src/features/crm/queries/contacts.test.tsx"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/create-refresh.test.ts"
  - "apps/web/src/features/crm/queries/create-refresh.ts"
  - "apps/web/src/features/crm/queries/dependencies.ts"
  - "apps/web/src/features/crm/queries/list-refresh.test.ts"
  - "apps/web/src/features/crm/queries/list-refresh.ts"
  - "apps/web/src/features/crm/queries/merges.test.ts"
  - "apps/web/src/features/crm/queries/merges.ts"
  - "apps/web/src/features/crm/queries/pipeline-transfer.test.ts"
  - "apps/web/src/features/crm/queries/pipeline-transfer.ts"
  - "apps/web/src/features/crm/queries/settings-commands.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/features/crm/views/create-write-outcome.test.tsx"
  - "apps/web/src/features/drive-view/queries/folder-creation.test.ts"
  - "apps/web/src/features/drive-view/queries/folder-creation.ts"
  - "apps/web/src/features/entity-appearance/AGENTS.md"
  - "apps/web/src/features/entity-appearance/appearance-dialog.tsx"
  - "apps/web/src/features/entity-appearance/appearance-transport.test.tsx"
  - "apps/web/src/features/entity-appearance/core/appearance.ts"
  - "apps/web/src/features/entity-appearance/queries/appearance-projects.test.ts"
  - "apps/web/src/features/entity-appearance/queries/appearance-readers.ts"
  - "apps/web/src/features/entity-appearance/queries/appearance-saved-views.test.ts"
  - "apps/web/src/features/entity-appearance/queries/appearance-soup.test.ts"
  - "apps/web/src/features/entity-appearance/queries/appearance.test.ts"
  - "apps/web/src/features/entity-appearance/queries/appearance.ts"
  - "apps/web/src/features/entity-appearance/queries/save-entity-appearance.ts"
  - "apps/web/src/features/entity/AGENTS.md"
  - "apps/web/src/features/entity/queries/bulk-delete-result.ts"
  - "apps/web/src/features/entity/queries/dss.test.tsx"
  - "apps/web/src/features/entity/queries/dss.ts"
  - "apps/web/src/features/entity/queries/rename.test.tsx"
  - "apps/web/src/features/entity/queries/rename.ts"
  - "apps/web/src/features/projects/queries/project-soup.ts"
  - "apps/web/src/lib/core/component/FileList/itemOperations.test.ts"
  - "apps/web/src/lib/core/component/FileList/itemOperations.ts"
  - "apps/web/src/lib/core/component/FileList/useItemOperations.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/graphql-cache/exchange/effect-errors.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-telemetry.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-telemetry.ts"
  - "apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/optimistic.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/appearance-write.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/appearance-write.html"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/appearance-write.playwright.config.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/appearance-write.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.test.ts"
  - "apps/web/src/lib/queries/channel/notification-refresh.ts"
  - "apps/web/src/lib/queries/database-sql/graphql-source.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.ts"
  - "apps/web/src/lib/queries/email/integration.test.ts"
  - "apps/web/src/lib/queries/email/integration.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/email/write-completion.test.tsx"
  - "apps/web/src/lib/queries/entity-optimistic-resolvers.ts"
  - "apps/web/src/lib/queries/favorites/graphql.test.tsx"
  - "apps/web/src/lib/queries/favorites/graphql.ts"
  - "apps/web/src/lib/queries/history/graphql.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cached-view.test.tsx"
  - "apps/web/src/lib/queries/history/tests/graphql.test.ts"
paths_total: 245
severity: user-facing
source: enriched
---

# fix(soup): return Soup rows from entity, CRM, appearance and create mutations

[#12519](https://github.com/macro-inc/macro/pull/12519), merged 2026-12-01.

## Symptom

Writes could trigger duplicate Soup requests or allow a mounted list to show stale or
duplicated rows. Some writes also could not replay through the durable GraphQL queue.

## Root cause

Client mutations explicitly refreshed lists already handled by revalidation, and several
REST paths returned no normalized row effects. Server readback could use the replica
before it caught up.

## Fix

`crates/graphql_entity_mutation/src/mutations.rs` supplies primary-backed effect rows
for eligible mutations. The web GraphQL clients apply returned rows and tombstones,
reconcile unavailable effects, and use the durable queue for additional writes. Drive
sends batched operations and other clients remove redundant refreshes.

## How it was found

The constituent changes measured redundant list reads after writes, including six reads
for three mounted lists on the uncached mail path.

## Prevention

`crates/complete_graph/src/schema/test/appearance_effects.rs`,
`entity_property_effects.rs`, and `crates/graphql_entity_mutation/src/mutations/test.rs`
cover effect responses. Web tests including
`apps/web/src/lib/queries/soup/graphql/reconciliation.test.ts` and
`apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts` cover
reconciliation and cache behavior.

## Prior art

- [#12373](https://github.com/macro-inc/macro/pull/12373): Removes redundant mail refreshes and restores cursor-order rereads.
- [#12408](https://github.com/macro-inc/macro/pull/12408): Adds primary-backed effect rows for entity mutations.
- [#12378](https://github.com/macro-inc/macro/pull/12378): Batches Drive mutations and applies their effects.
- [#12383](https://github.com/macro-inc/macro/pull/12383): Returns normalized rows for CRM creates.
- [#12387](https://github.com/macro-inc/macro/pull/12387): Returns CRM edit and merge effects.
- [#12409](https://github.com/macro-inc/macro/pull/12409): Returns normalized rows from appearance saves.
- [#12410](https://github.com/macro-inc/macro/pull/12410): Uses returned rows to release Done and delete overlays.
- [#12414](https://github.com/macro-inc/macro/pull/12414): Moves composer tag saves into the durable queue.
