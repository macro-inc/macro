---
pr: 13336
title: "fix(databases): revert recurring Granola and Notion table sync"
date: 2026-12-03
area: "databases"
crates:
  - "ai_tools"
  - "crm"
  - "database_syncs"
  - "src"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-037fc8b2e9c5eeb8df2bd0ccc7460f8c1ffdddbb7b5b002fdc5f7142770c86f2.json"
  - ".sqlx/query-0a62b118a072c278cd296ddf8dae219a7d1fddd79b230015f14828ab5f93e256.json"
  - ".sqlx/query-0f557a825ea233f389bffa55bc5b6211c40eab4405eaac50d19bddaa5133e4e5.json"
  - ".sqlx/query-1b33f9c2994b728ccd6a875683254f913c3dd49b8cd0e8d0535367ad889d89dc.json"
  - ".sqlx/query-29cc1395c1bbdb2b1442768377954b58632bf857bc0bab4d305b2aa4456ccedb.json"
  - ".sqlx/query-2f8224f8866682ac2f5ab04ef64be743b1b7af04fb987a44a9d5546381a570ea.json"
  - ".sqlx/query-4417b06c6e633f67e94d313aeaf0a95b0b308911046a50c78614798f7bd92713.json"
  - ".sqlx/query-5e4c4f6a4c786ff45940910dc3ec936452e1dcd2a2eac098efdd21861c4e1449.json"
  - ".sqlx/query-69badeccb194f390aa1a646dec570c4b683af2404a05970bd10256fa1aae5c45.json"
  - ".sqlx/query-6ef461332a94863748e8574aa9d34db9275a1d397c5bb972b2e46b1a8caf0bca.json"
  - ".sqlx/query-78176715c9c48f549cae887a214fa5f4f7dba4f16c07d67925f0632cee54dd7e.json"
  - ".sqlx/query-804c83251f876c7aa8e75cb99bbca9bf3332f5d0bd38d7aff1e57b004ba0bcc4.json"
  - ".sqlx/query-837450bbcc82b6e80fba0ee316b6710e0cccb52161ab79aae2d84e0a9c6edf75.json"
  - ".sqlx/query-862b1461bafece4403305252943e622f6ddb4750f5b2b25fdb063a8d555b82bf.json"
  - ".sqlx/query-8a864fc29ab876193a346a4ee8a638b0dfd1b2f70c42c7a612f24c2513c586bc.json"
  - ".sqlx/query-8adf553f1d4420a155f74eaa84dedfb47bde5739ae3304ef669cc01407c76e96.json"
  - ".sqlx/query-8ec8c92170b254237fb2683c88352ace7de9327d87eeb8f4da7150c8ecee5dd9.json"
  - ".sqlx/query-9c5d766f2fb1a863fbd0c2ef4e6e8babae9bc8c170aadd9eaf3e5309dc14747a.json"
  - ".sqlx/query-a19635ef0631a91e3fcc13a1a03afb415773ef7dd76124dec40b4822018a4cb9.json"
  - ".sqlx/query-a5540f98f2e3a044646d32c258a386949b6babfe0b1c7163a4f0f7e81d6027fa.json"
  - ".sqlx/query-a5cd858db32b31f366a055152bba18ae94d4a43b0096afa9eb522a4adec17934.json"
  - ".sqlx/query-ac0f39b03f072b4f5cd8dbd93222e491977b0be649f04e6c9d58b3f0843cf576.json"
  - ".sqlx/query-ac4c517dcbad04239f866cc55ad31bfbd609672ec294f1ef4fe8f0a82911d9d7.json"
  - ".sqlx/query-b5c7e8dc9da3ea971f3563c1bd78f17b238b464201b956740f214f22b686a7e7.json"
  - ".sqlx/query-bed2c898e3d86d66f594f4746f9c9486502341ad07188969fa9581e9af6a2208.json"
  - ".sqlx/query-c816339242b50e88fedebca5cfe54766f58eff3374d5122dd9108d44a01b85cd.json"
  - ".sqlx/query-ded3d9b4859766465e94872a92285402f170bff62ea315c84881bce3648c6bd3.json"
  - ".sqlx/query-ef5cef2e516974c2c490e3b85251093e14ca9684fb4698c2740630bceca8e2b8.json"
  - ".sqlx/query-efdc43134df826b51f04a358285789c46e5e090a9e33d54af2881b18fa570e8b.json"
  - ".sqlx/query-f7f38c0720c7e8b976c8e601becdabb4e4ed8439d20e0907118ccc65f40b21ab.json"
  - ".sqlx/query-fcee15572f69a3e3be73825baaade8e35340f56f7b698f6a9eacd18a61dc092e.json"
  - "Cargo.lock"
  - "Cargo.toml"
  - "apps/web/src/features/block-database/component/SyncDialog.tsx"
  - "apps/web/src/features/block-database/component/SyncSourceOptions.tsx"
  - "apps/web/src/features/block-database/component/TopBar.tsx"
  - "apps/web/src/features/block-database/core/database-syncs.ts"
  - "apps/web/src/features/block-database/queries/database-syncs-create.test.ts"
  - "apps/web/src/features/block-database/queries/database-syncs.test.ts"
  - "apps/web/src/features/block-database/queries/database-syncs.ts"
  - "apps/web/src/features/block-database/queries/keys.ts"
  - "apps/web/src/features/block-database/views/SyncedDatabaseDialog.tsx"
  - "apps/web/src/features/block-database/views/database-page-actions.test.tsx"
  - "apps/web/src/features/block-database/views/database-page-actions.tsx"
  - "apps/web/src/features/block-database/views/mobile/database-header.tsx"
  - "apps/web/src/features/block-database/views/open-synced-database-dialog.tsx"
  - "apps/web/src/features/block-database/views/shared/database-title-menu.ts"
  - "apps/web/src/features/block-database/views/shared/database-transfers.tsx"
  - "apps/web/src/features/block-database/views/sync-pickers.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/core/create-menu-details.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/create.ts"
  - "apps/web/src/lib/i18n/locales/en/database-syncs.ts"
  - "apps/web/src/lib/service-clients/service-cognition/database-syncs.test.ts"
  - "apps/web/src/lib/service-clients/service-cognition/database-syncs.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/createDatabaseSyncRequest.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSync.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncColumn.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncDetachReason.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncDetachedColumn.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncFailure.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncField.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncFieldOneOf.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncFieldOneOfSource.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncFieldOneOfThree.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncFieldOneOfThreeSource.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncGranolaField.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncGranolaSource.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncLastSyncedAt.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncNotionDataSource.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncNotionSource.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncSource.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncSourceOneOf.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncSourceOneOfKind.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncSourceOneOfThree.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncSourceOneOfThreeKind.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncSources.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatus.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOf.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOfFive.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOfFiveState.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOfSeven.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOfSevenState.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOfState.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOfThree.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/databaseSyncStatusOneOfThreeState.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/listDatabaseSyncsResponse.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/ai_tools/src/import_workspace.rs"
  - "crates/crm/src/inbound/pipelines.rs"
  - "crates/database_syncs/AGENTS.md"
  - "crates/database_syncs/CLAUDE.md"
  - "crates/database_syncs/Cargo.toml"
  - "crates/database_syncs/src/domain.rs"
  - "crates/database_syncs/src/domain/columns.rs"
  - "crates/database_syncs/src/domain/columns/test.rs"
paths_total: 166
severity: user-facing
source: backfilled
---

# fix(databases): revert recurring Granola and Notion table sync

[#13336](https://github.com/macro-inc/macro/pull/13336), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Notion and Granola need one-time imports. Recurring table mirroring adds a separate lifecycle that is unnecessary for those imports.

## Fix

- Revert the recurring table-sync feature from #9984 and #9985, including the background worker, cognition routes, web actions, and SDK methods.
- Preserve the existing Notion importer and Granola history backfill, along with the shared import reader fixes, idempotent database creation, and delete retry behavior.
- Refresh the web and SDK API surfaces, tool snapshots, dependency closures, and SQLx cache for the removal.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/queries/database-syncs-create.test.ts`
- `apps/web/src/features/block-database/queries/database-syncs.test.ts`
- `apps/web/src/features/block-database/views/database-page-actions.test.tsx`
- `apps/web/src/features/block-database/views/sync-pickers.test.tsx`
- `apps/web/src/lib/service-clients/service-cognition/database-syncs.test.ts`

## Prior art

_not recorded_
