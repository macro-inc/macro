---
pr: 915
title: "fix(email): say that removing a shared inbox no one else has clears it"
date: 2026-12-11
area: "email"
crates:
  - "email_core"
  - "email_db_client"
  - "email_types"
  - "email_service"
  - "web"
paths:
  - ".sqlx/query-9ee03e33dc4eb7bc899b1d2fb59a80f784027875672af2c2dd5a97392341a077.json"
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/link.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/tests/email-e2e/ledger/manifest/settings.ts"
  - "apps/web/tests/email-e2e/states-settings-remove.spec.ts"
  - "crates/email/email/core/src/mailbox/catalog.rs"
  - "crates/email/email/core/src/mailbox/catalog/test.rs"
  - "crates/email/email/core/src/mailbox/lifecycle.rs"
  - "crates/email/email_db_client/src/links/get.rs"
  - "crates/email/email_db_client/src/links/get/test.rs"
  - "crates/types/models/email_types/src/email/api/link.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "postmortems/2026/2026-12-11-pr915-say-that-removing-a-shared-inbox-no-one-else-has-clears-it.md"
  - "services/email_service/src/api/email/links/list.rs"
  - "services/email_service/src/outbound/inbox_catalog.rs"
severity: user-facing
source: written
---

# fix(email): say that removing a shared inbox no one else has clears it

[#915](https://github.com/macro-inc/macro-internal/pull/915).

## Symptom

In Settings → Email, Remove on an inbox someone shared with you always asked "Remove access to X? The inbox and its data stay with its owner." When you were the last person with access to a shared inbox (a mailbox two people connected, held by its own account), the removal instead disconnected it, clearing its email data from Macro and ending its CRM sharing. The dialog promised the opposite of what happened.

## Root cause

Whether a removal only detaches the caller or disconnects the inbox is decided on the server (`removal()` in the mailbox lifecycle): the owner disconnects, and so does the last remaining delegate of a promoted shared inbox. The links list the dialog reads carried ownership but not that decision, so the client chose its copy from ownership alone and treated every non-owned inbox as one that stays with someone else.

## Fix

The decision is now a pure function, `lifecycle::removal_disconnects`, used by `removal()` and by the inbox catalog. The links query adds two facts per inbox: whether it is a promoted shared inbox, and whether anyone other than the caller still has a delegation edge to it. The catalog turns them into `removal_disconnects` on each `GET /email/links` entry. Settings → Email shows "Remove X? No one else has access to it, so this clears all of its email data from Macro and cannot be undone." when it is true for an inbox you don't own. The field is additive and defaults to false, so a web build ahead of email-service keeps the old copy.

## How it was found

A dev walk of CRM shared inboxes: removing the last delegate of a promoted shared inbox tore it down while the dialog said its data stayed.

## Prevention

- Catalog unit tests fail if the listing and the removal rule disagree for the owner, a delegate with others, the last delegate, or a delegate of a non-promoted inbox.
- A DB test covers both new facts across promotion and a second delegate.
- The email e2e Remove spec drops the other delegation edges and expects the new copy (ledger row STX-204).

## Prior art

- [#13798](https://github.com/macro-inc/macro/pull/13798) (`postmortems/2026/2026-12-04-pr13798-show-an-inbox-as-removing-until-its-disconnect-finishes.md`): added `removing` to the links list as an additive field derived in the domain, with the web tolerating its absence; the same shape here.
- [#5702](https://github.com/macro-inc/macro/pull/5702) (`postmortems/2026/2026-08-18-pr5702-offer-turn-off-wherever-calendar-data-exists.md`): the client must not guess a server fact from permissions; the links list returns it and Settings reads it.
- [#8430](https://github.com/macro-inc/macro/pull/8430) (`postmortems/2026/2026-10-22-pr8430-stop-delegates-tearing-down-the-owner-s-inbox-via.md`): the lifecycle's ownership rule is the single source of truth for what a removal does; this shares it with the listing.
- [#4018](https://github.com/macro-inc/macro/pull/4018) (`postmortems/2026/2026-06-11-pr4018-scope-inbox-delegation-edges-to-individual-links.md`): delegation edges are per link, so "anyone else" counts edges on that link.
- [#895](https://github.com/macro-inc/macro-internal/pull/895) (`postmortems/2026/2026-12-11-pr895-show-shared-inbox-copy-after-crm-sharing-stops-and-ask-to-share-in-the-app.md`): shared-inbox copy written for a member's own mailbox, one surface over.
- [#894](https://github.com/macro-inc/macro-internal/pull/894) (`postmortems/2026/2026-12-11-pr894-promise-no-restore-or-removal-when-api-refuses-domain.md`): a confirmation promises only what the server will do, asserted by a test that fails on the old text.
- [#760](https://github.com/macro-inc/macro-internal/pull/760) (`postmortems/2026/2026-12-10-pr760-show-each-shared-mailboxs-remove-on-its-row.md`): a shared mailbox's CRM row also has a Remove, but it removes the records the mailbox added, not the inbox, so it needed no change.
