---
pr: 603
title: "fix(crm): leave inline signature images out of a record's Files"
date: 2026-12-10
area: "crm"
crates:
  - "email_utils"
  - "email_db_client"
  - "email_service"
  - "soup_outbound"
  - "frecency_outbound"
  - "apps/web"
paths:
  - "apps/web/src/features/email-message/core/inline-images-cases.json"
  - "apps/web/src/features/email-message/core/inline-images.test.ts"
  - "apps/web/src/features/email-message/core/inline-images.ts"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "crates/email/email_db_client/AGENTS.md"
  - "crates/email/email_db_client/src/attachments/provider.rs"
  - "crates/email/email_db_client/src/attachments/provider/test.rs"
  - "crates/email/email_db_client/src/messages/insert.rs"
  - "crates/email/email_db_client/src/messages/insert/test.rs"
  - "crates/email/email_utils/AGENTS.md"
  - "crates/email/email_utils/Cargo.toml"
  - "crates/email/email_utils/src/inline_images.rs"
  - "crates/email/email_utils/src/inline_images/test.rs"
  - "crates/email/email_utils/src/lib.rs"
  - "crates/entities/frecency/outbound/src/postgres/dynamic.rs"
  - "crates/entities/frecency/outbound/src/postgres/dynamic_tests.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210090439_email_attachments_shown_inline.sql"
  - "crates/search/item_filters/src/ast/document.rs"
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/dynamic.rs"
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/expanded/tests.rs"
  - "docs/agent-guide/crm.md"
  - "docs/runbooks/email-attachment-shown-inline-backfill.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/bin/backfill_shown_inline/inbound.rs"
  - "services/email_service/src/bin/backfill_shown_inline/inbound/test.rs"
  - "services/email_service/src/bin/backfill_shown_inline/main.rs"
  - "services/email_service/src/bin/backfill_shown_inline/outbound.rs"
  - "services/email_service/src/bin/backfill_shown_inline/outbound/rds-us-east-1-bundle.pem"
  - "services/email_service/src/bin/backfill_shown_inline/outbound/test.rs"
  - "services/email_service/src/bin/backfill_shown_inline/test.rs"
  - "services/email_service/src/util/upload_attachment.rs"
severity: user-facing
source: written
---

# fix(crm): leave inline signature images out of a record's Files

[#603](https://github.com/macro-inc/macro-internal/pull/603).

## Symptom

A company's or contact's Files tab listed the inline signature images of
emails exchanged with its people (image001.png, image002.gif, …), once per
message, crowding out the files people actually sent. The email thread's own
attachment list already hid them.

## Root cause

Files lists documents linked to an email attachment whose message involves
the record's people (Soup's `emailAttachmentParticipant` predicate). An image
becomes such a document only when something imports it on demand (opening it,
or the SDK's attachment-to-document call, which forwarding makes for every
attachment). The rule that tells an inline image from a real attachment (the
body shows its Content-ID through a `cid:` image) existed only in the web
thread view, so the server-side list had no way to apply it.

## Fix

`email_attachments.shown_inline` stores that rule's answer, computed by a
Rust port of the thread's rule that runs the same test cases as the web code.
Messages store it with their attachments, an import fills it when empty, and
a reviewed backfill covers attachments already linked to documents (not run
by this PR). Soup and frecency skip attachments marked inline; NULL counts as
not inline, and a document also attached normally still lists.

## How it was found

A user report of a company whose Files tab showed only signature images.

## Prevention

`inline-images-cases.json` is read by both the web and the Rust tests, so the
two copies of the rule cannot drift. Database tests cover storing the value,
filling only empty and unlocked rows, the Files predicate with inline,
normally attached and uncomputed attachments, and the backfill's resumable
pages.

## Prior art

- [macro-inc/macro#8035](https://github.com/macro-inc/macro/pull/8035)
  (`postmortems/2026/2026-10-14-pr8035-link-inline-images-when-forwarding-or-quoting.md`):
  the inline rule follows `cid:` references the body actually renders; a
  Content-ID alone is not enough.
- [macro-inc/macro#9613](https://github.com/macro-inc/macro/pull/9613)
  (`postmortems/2026/2026-11-04-pr9613-load-contact-files-without-an-email-address.md`):
  the earlier Files tab fix in the same query.
- [macro-inc/macro#3776](https://github.com/macro-inc/macro/pull/3776)
  (`postmortems/2026/2026-06-04-pr3776-email-attachments-showing-in-documents-view.md`):
  the same kind of leak of email attachments into a document list.
- [macro-inc/macro#445](https://github.com/macro-inc/macro/pull/445),
  [#12050](https://github.com/macro-inc/macro/pull/12050) and
  [#12152](https://github.com/macro-inc/macro/pull/12152): backfills over the
  email tables run outside migrations, in short bounded batches that can
  resume; the backfill here follows them.
