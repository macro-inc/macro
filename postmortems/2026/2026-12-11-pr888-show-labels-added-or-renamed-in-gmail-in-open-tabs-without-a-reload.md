---
pr: 888
title: "fix(email): show labels added or renamed in Gmail in open tabs without a reload"
date: 2026-12-11
area: "email"
crates:
  - "email_core"
  - "email_types"
  - "email_service"
  - "email_e2e"
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/search-empty-reading.ts"
  - "apps/web/src/lib/queries/auth/account-scope.ts"
  - "apps/web/src/lib/queries/email/keys.ts"
  - "apps/web/src/lib/queries/email/label-mutations.ts"
  - "apps/web/src/lib/queries/email/labels.test.ts"
  - "apps/web/src/lib/queries/email/labels.ts"
  - "apps/web/src/lib/queries/email/nested-labels.test.ts"
  - "apps/web/src/lib/queries/email/sync.test.ts"
  - "apps/web/src/lib/queries/email/sync.ts"
  - "crates/email/email/core/src/mailbox/inbox_sync/catalog.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/ports.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/stored_catalog.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/events.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/fakes.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/history.rs"
  - "crates/email/email/core/src/mailbox/inbox_sync/test/labels.rs"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "crates/testing/email_e2e/coverage/sources.toml"
  - "crates/testing/email_e2e/tests/state_labels.rs"
  - "crates/types/models/email_types/src/email/api/refresh.rs"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-11-pr888-show-labels-added-or-renamed-in-gmail-in-open-tabs-without-a-reload.md"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync.rs"
severity: user-facing
source: written
---

# fix(email): show labels added or renamed in Gmail in open tabs without a reload

[#888](https://github.com/macro-inc/macro-internal/pull/888), opened 2026-12-11.

## Symptom

A Gmail label added or renamed in Gmail itself showed in an open Macro tab only after a reload. This affected the sidebar's label names, the Labels dialog, `label:` suggestions in Mail search and routine label pickers. The database had the change within seconds of the inbox's next sync.

## Root cause

There were two gaps:

- **No event.** Gmail inbox sync stored a catalog change (`sync_labels`, from the catalog refresh a push runs once its window has passed, or from the read for a label a message names) and told nobody. `refresh_email` had no event for the catalog.
- **A cache outside the GraphQL cache.** The web read the catalog through a TanStack query with a five-minute stale time and no refetch on focus. It kept its own copy outside the normalized GraphQL cache, so even a fresh catalog read elsewhere could not reach it.

## Fix

- `sync_labels` reports whether it changed the stored catalog. Both catalog paths then send `refresh_email` `label_catalog_updated` to the owner, with the sync's trace context.
- The web reads the catalog live through the GraphQL cache, as it reads mail accounts and Focus.
- A refresh reads `network-only` through a mounted reader's own `refetch`, so every reader in the tab shares one answer and other tabs follow the cache. A one-off `client.query` would not work: a mounted query drops an answer that lacks its cache authorization epoch, clears its rows and reads again.
- Label writes refresh the same way, and so does a gateway reconnect, which the TanStack query had through its `email` root.
- A reader that mounts within five minutes of a stored answer reads the cache alone, as the TanStack stale time did, and the reader memoizes `enabled`, so typing a label search sends no read per keystroke.
- The rule that a catalog the cache could not store is an error with Retry stays, after one more read, as the TanStack query's single retry did.

## How it was found

The dev walk of the label management release renamed a label in Gmail's settings. The new name reached the database in about four seconds, but the open tab showed it only after a reload.

## Prevention

- Inbox sync unit tests pin that a changed catalog announces once, after it is stored, and that an unchanged or unrefreshed one announces nothing.
- Web unit tests pin that an open reader shows a renamed label after a refresh, with one read however many readers are mounted.
- An email e2e scenario checks the gateway push for a label added and for one renamed in Gmail, and checks that a push with no change sends none. Its gateway event is in the e2e coverage ledger.

## Prior art

- [#9521](https://github.com/macro-inc/macro/pull/9521): the `focus_updated` event and the mounted reader refetch this change copies.
- [#13731](https://github.com/macro-inc/macro/pull/13731): the stored catalog and its five-minute window. Gmail's history doesn't record renames, so the catalog refresh is the one place they are seen, and it must never fail or requeue the push.
- [#13798](https://github.com/macro-inc/macro/pull/13798): Mail's account catalog refreshed through the GraphQL cache on a completion event.
- [#12526](https://github.com/macro-inc/macro/pull/12526): realtime changes reached the normalized cache but not a TanStack copy beside it. This is the same split as the label catalog.
- [#10848](https://github.com/macro-inc/macro/pull/10848): the cache authorization epoch that makes a mounted query drop a one-off read.
- [#810](https://github.com/macro-inc/macro-internal/pull/810): label management, and why label writes need the catalog in the cache.
