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
source: backfilled
---

# fix(soup): return Soup rows from entity, CRM, appearance and create mutations

[#12519](https://github.com/macro-inc/macro/pull/12519), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

After a write, the web app read every mounted Soup list again: twice without the normalized cache (the network revalidation exchange already re-reads every mounted query), and needlessly with it, because the cache can keep a list current from the rows the write returns (FE-58). Several writes also could not return rows at all (REST-only CRM creates and edits, pipeline imports, appearance and composer tag saves, Drive's one-mutation-per-row actions), so they could not enter the durable GraphQL queue or replay offline. The server built returned rows through the replica, so a lagging replica returned a stale row or none.

## Fix

| PR | Change | Carried verification (measured on the original head) |
| --- | --- | --- |
| #12373 | Mail archive, bulk archive, mark seen and mark unread no longer run a second Soup refresh without the cache; paged lists re-read their own pages in cursor order, so a write that moves a page boundary no longer shows a row twice and drops another. | Soup reads per write, 3/6 lists: 6 → 3 and 12 → 6; duplicated/missing rows after an archive 1/1 → 0/0. |
| #12394 | Same for notification writes (by entity and by ID) and renames, including the rename preview refresh. | 3 lists: 9 → 3 (entity), 6 → 3 (IDs and rename). |
| #12408 | Entity moves, trash, restore, delete, duplicate and share-policy writes read only the lists the write leaves stale, after commit; mutation effects hydrate from the primary. | Uncached double reads removed; cached lists maintained from returned rows; primary-read test. |
| #12378 | Drive moves, removals and copies send one batched GraphQL mutation and apply returned effects. | Chromium, 100 entities, 3 lists: 303 → 3 reads cache off, 3 → 0 cache on. |
| #12383 | CRM company and contact creates return Soup rows through GraphQL. | 58 focused web tests and browser measurements; DB plans at 1.1M rows. |
| #12387 | CRM renames, domain edits and merges return effects (updated rows and merge tombstones). | Focused tests; same exact-ID queries as #12383. |
| #12391 | Pipeline imports return normalized rows. | Focused tests; 500-row batch plans at 1.1M rows. |
| #12407 | The device cache maintains CRM lists (CRM partitions, `viewed_updated` sort, Quick Access contacts). | Real app, team contact create: CRM list reads 5 → 1. |
| #12409 | Appearance saves go through GraphQL and return Soup rows; a missing changed row is reported so the client reads its lists again. | Initiative save, cache off: 16 → 8 reads (8 lists), 32 → 16 (16 lists). |
| #12410 | Done and bulk-delete overlays release on returned rows instead of re-reading lists. | GraphQL delete: 8 → 0 / 16 → 0 maintained; 16 → 8 / 32 → 16 cache unavailable. |
| #12414 | Composer tag saves go through GraphQL and the shared replay queue. | Tag-save reads unchanged (16/32): the reply has no notification snapshot; regression test red on the old head, green on the final one. |

Proof pages for every PR except #12407 were recorded off GitHub; their summaries are in the originals' bodies.

## How it was found

_not recorded_

## Prevention

On the head with `main` (7e07617406e, with #12500 and #12504 squash-merged) merged:

- The nine conflicted files took this branch's version (`main`'s matched the merged #12500 or #12504 head). One cleanly merged file, `create-soup-live-query.ts`, had #12500's two hook types twice and took this branch's version too. The diff against `main` touches the same 245 files the stack changes. `bun run check`, `just check`, the schema and generated GraphQL types (regenerated, no diff) and `cargo check` of `document_storage_service` and `graphql_soup_filter_input` pass; `vitest related` over the resolved files and `merges.ts` ran 687 files, 8,108 tests, all passing.

On the earlier `main` merge (53d77b72623):

- `bun run check` (schema checks, TypeScript, Biome) and `just check` pass; `static_assets/schema.graphql` and the generated GraphQL types were regenerated, not hand-merged. `vitest related` over the files both sides changed (normalized cache operations, mutation coverage, Soup utils, email client) and the calendar color hook ran 566 files, 6,070 tests, all passing.

On the earlier `main` merge (62ca4163c56):

- `bun run check` and `just check` pass; `vitest related` over the CRM and Soup files both sides changed and `merges.ts` ran 307 files, 3,490 tests, all passing. The exchange, CRM edit and CRM query tests (36 files, 285 tests) pass, with new tests for the answer-first read, its failure and a lost answer, and for the merge refresh reading its lists only when that read failed. `vitest related` over the exchange and the CRM edits ran 583 files, 6,516 tests, all passing. An independent review of the fix found nothing left.
- CRM, on the earlier `main` merge (9d9911447ec): the 89 CRM feature test files and the CRM edit tests pass (`crm/architecture.test.ts` times out at 5 s under load and passes alone); `vitest related` over `merges.ts` ran 291 files, 3,308 tests, all passing.
- `bun run check` and `just check` pass after both merges; `static_assets/schema.graphql` and the generated GraphQL types regenerate with no diff. Vitest over the 110 test files changed against `main` (109 run, 2,577 tests) and `vitest related` over `mutation-queue-runner.ts` and `logout.ts` (642 files, 7,465 tests) pass.
- `CI gate` passed on the #12500 merge commit (2b1ffaefe04) with `main` as the run's base.

With #12500 merged:

- `bun run check` (schema checks, TypeScript, Biome) and `just check` pass; `static_assets/schema.graphql` and the generated GraphQL types regenerate with no diff; schema compatibility with the merge base passes.
- Vitest (`--maxWorkers=4`): the 83 test files this branch changes against `main` pass (1,769 tests); `vitest related` over the five conflicted source files ran 608 files, 6,704 tests, all passing.
- Rust, against a local migrated Postgres: `complete_graph`, `graphql_crm`, `graphql_email`, `graphql_entity_mutation`, `graphql_soup`, `graphql_soup_filter_input`, `soup` (all features, 478 tests) and `soup-filter-cache-adapter` pass.
- An indep

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/12519)._

## Prior art

_not recorded_
