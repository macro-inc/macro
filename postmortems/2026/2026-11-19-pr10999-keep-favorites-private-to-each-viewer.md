---
pr: 10999
title: "fix(passwords): keep favorites private to each viewer"
date: 2026-11-19
area: "passwords"
crates:
  - "document_storage_service"
  - "macro_db_client"
  - "passwords"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-2e983f9bc9766908171b652a7e63a275795514510560a80d5eeaeb5db58f6033.json"
  - ".sqlx/query-4906114bfeb4321cb713d8f5565bef4d141c209f2518b129675b29ea84173156.json"
  - ".sqlx/query-93078aa8580f9b3c127f5415cfc30539d0457d7c8958692962a601e29addf9b8.json"
  - ".sqlx/query-b0bf106361a67a062a07836175f93a1aff2ebb3623c4256570816048a0d89d57.json"
  - ".sqlx/query-dd647bfa0f8f6e7b0806a7a9a2ff9e51c0f9f5341fadd873645a360091fc04a5.json"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/passwords/browser-test/vault.browser.e2e.ts"
  - "apps/web/src/features/passwords/components/item-detail.tsx"
  - "apps/web/src/features/passwords/components/item-form.tsx"
  - "apps/web/src/features/passwords/context/passwords-context.tsx"
  - "apps/web/src/features/passwords/primitives/vault.ts"
  - "apps/web/src/features/passwords/queries/source.ts"
  - "apps/web/src/features/passwords/tests/fake-source.ts"
  - "apps/web/src/features/passwords/tests/item-form.test.tsx"
  - "apps/web/src/features/passwords/tests/source.test.ts"
  - "apps/web/src/features/passwords/tests/vault.test.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/passwordItemFields.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/passwordPatchItem.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/passwordWriteItem.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261119085328_password_item_favorites.down.sql"
  - "crates/macro_db_client/migrations/20261119085328_password_item_favorites.up.sql"
  - "crates/macro_db_client/migrations/20261119085330_password_item_favorites_backfill.down.sql"
  - "crates/macro_db_client/migrations/20261119085330_password_item_favorites_backfill.up.sql"
  - "crates/passwords/AGENTS.md"
  - "crates/passwords/src/domain/models.rs"
  - "crates/passwords/src/domain/ports.rs"
  - "crates/passwords/src/domain/service.rs"
  - "crates/passwords/src/domain/service/fakes.rs"
  - "crates/passwords/src/domain/service/import.rs"
  - "crates/passwords/src/domain/service/import/test.rs"
  - "crates/passwords/src/domain/service/test.rs"
  - "crates/passwords/src/inbound/router.rs"
  - "crates/passwords/src/inbound/router/test.rs"
  - "crates/passwords/src/inbound/router/test/admission.rs"
  - "crates/passwords/src/outbound/postgres.rs"
  - "crates/passwords/src/outbound/postgres/favorites.rs"
  - "crates/passwords/src/outbound/postgres/favorites/test.rs"
  - "docs/agent-guide/passwords.md"
  - "docs/design/passwords.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/swagger.rs"
severity: user-facing
source: enriched
---

# fix(passwords): keep favorites private to each viewer

[#10999](https://github.com/macro-inc/macro/pull/10999), merged 2026-11-19.

## Symptom

A view-only team vault member could see a star but could not use it. A star by an editor changed other members' Favorites.

## Root cause

Favorite state lived on shared item metadata and used the credential edit path.

## Fix

The vault adds viewer-specific favorites with dedicated endpoints gated by view access. The migration seeds eligible legacy favorites for creators, and the UI updates its own pending state.

## How it was found

_not recorded_

## Prevention

`passwords/src/outbound/postgres/favorites/test.rs` covers the private preference storage.

## Prior art

None found.
