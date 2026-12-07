---
pr: 13798
title: "fix(email): show an inbox as removing until its disconnect finishes"
date: 2026-12-04
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "graphql_email"
  - "models_email"
  - "email_service"
  - "web"
  - "docs"
  - "sdk"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/email-compose/queries/inbox-source.test.ts"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/features/settings/browser-test/signatures/services.ts"
  - "apps/web/src/lib/queries/email/link-selection.test.tsx"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/email-accounts.ts"
  - "apps/web/src/lib/queries/email/link-removal.test.ts"
  - "apps/web/src/lib/queries/email/link-removal.ts"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/queries/email/mail-accounts.ts"
  - "apps/web/src/lib/queries/email/settings.test.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/link.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/catalog.rs"
  - "crates/email/src/domain/mailbox/catalog/test.rs"
  - "crates/email/src/domain/mailbox/link_manager/deletion.rs"
  - "crates/email/src/domain/models/link.rs"
  - "crates/email/src/domain/models/link/test.rs"
  - "crates/email/src/domain/service/user/test.rs"
  - "crates/email/src/outbound/email_pg_repo/link.rs"
  - "crates/email/src/outbound/email_pg_repo/test/link.rs"
  - "crates/email_db_client/src/links/get.rs"
  - "crates/email_db_client/src/links/get/test.rs"
  - "crates/graphql_email/src/user_objects.rs"
  - "crates/models_email/src/email/api/link.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "postmortems/2026/2026-12-04-pr13798-show-an-inbox-as-removing-until-its-disconnect-finishes.md"
  - "services/email_service/src/api/email/links/list.rs"
  - "services/email_service/src/outbound/inbox_catalog.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: written
---

# fix(email): show an inbox as removing until its disconnect finishes

[#13798](https://github.com/macro-inc/macro/pull/13798), pending merge; written 2026-12-04.

## Symptom

Removing an inbox in Settings → Email looked like it did nothing: the row disappeared, then came back as "Disabled" with a Remove button that did nothing when pressed again. Mail and the From, calendar, booking and AI pickers kept offering the inbox, and nothing said when it was finally gone, which for a large mailbox is minutes to hours later.

## Root cause

The server records a removal (`disconnect_requested_at`, then `deleting_at`) and keeps the link until its background teardown deletes it, but `EmailSyncStatus::derive` never read either timestamp, so a removing inbox reported `INACTIVE` like a paused one. The web dropped the row optimistically and skipped the refetch to avoid resurrecting it; the next focus refetch brought it back. Mail's GraphQL account catalog and every links reader treated it as usable, and no client noticed the inbox leaving the list.

## Fix

The domain derives `Removing` first from either timestamp. REST `/email/links` adds `removing: bool` (keeping `sync_status: INACTIVE` for released clients), and GraphQL `syncStatus` gains `REMOVING`. The web's links and Mail account queries leave removing inboxes out of every picker by default. Settings and Mail's account switcher list them as "Removing…" with no actions, and the links read announces each one that leaves the list.

## How it was found

A user report of a disconnect that seemed not to take effect, then code reading of the disconnect path and the links reads.

## Prevention

`link-removal.test.ts` covers the helpers the links read and the remove mutation use (own inbox marked removing, shared inbox dropped, removing inboxes left out of usable links, which inboxes finished removing); a local stack walk covered their wiring in Settings and Mail; `email_db_client/src/links/get/test.rs` and `email_pg_repo/test/link.rs` cover both inbox reads reporting removal from disconnect through deletion; `domain/models/link/test.rs` covers the status precedence.

## Prior art

- [#11313](https://github.com/macro-inc/macro/pull/11313): search hid a disconnecting mailbox only once its purge finished; the fix keyed off `disconnect_requested_at`, the same start of removal this one reads.
- [#7914](https://github.com/macro-inc/macro/pull/7914): made mailbox purges incremental, which is why a removal now spans minutes to hours and needs a visible state.
- [#11449](https://github.com/macro-inc/macro/pull/11449): removed inboxes whose owner's account was gone; the teardown path this status covers.
