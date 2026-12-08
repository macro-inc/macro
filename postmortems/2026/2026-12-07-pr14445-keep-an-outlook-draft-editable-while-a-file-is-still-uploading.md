---
pr: 14445
title: "fix(email): keep an Outlook draft editable while a file is still uploading"
date: 2026-12-07
area: "email"
crates:
  - "email_outbound"
  - "web"
paths:
  - ".sqlx/query-432a515513a113dddfb46b361468519b479ccf8f1152fe28438d3b4ebac258ed.json"
  - ".sqlx/query-ccfe6897e7f7afdcb464ef222693ad8c37e082ab4d166b41602e1dc265b43666.json"
  - "apps/web/tests/email-e2e/states-compose-elsewhere.spec.ts"
  - "crates/email/email/outbound/src/mailbox_pg/drafts.rs"
  - "crates/email/email/outbound/src/mailbox_pg/drafts/test.rs"
severity: user-facing
source: written
---

# fix(email): keep an Outlook draft editable while a file is still uploading

[#14445](https://github.com/macro-inc/macro/pull/14445), merged 2026-12-07.

## Symptom

An Outlook draft with a file still uploading turned read-only a few seconds after the file was added, with "Access to this inbox has changed". The email browser suite's Outlook "an attachment still uploading shows as unfinished there" spec failed the same way on main whenever the service reached the draft before the second browser opened it.

## Root cause

Every save of an Outlook or IMAP draft ends in `start_delivery`. It answered `Denied` for a draft with a file still uploading or a transfer under way before checking whether any delivery was due, and the worker settles `Denied` as a revoked grant (`access_revoked`, `cancelled`). Adding a file is itself a save, so the upload's own save cancelled the draft. The check dates from the first Outlook draft work (#7461).

## Fix

`start_delivery` checks first whether a delivery is due and answers `NotDue` when none is, so a save during an upload goes through. A due delivery that is blocked is still refused and left unclaimed; no current write path reaches that state, and waiting there would make the claim window reclaim the draft in a loop.

## How it was found

Main's email browser runs failed intermittently on the spec; a local run on the suite's stack showed the draft's operation settling as `CANCELLED ACCESS_REVOKED` right after the upload registered.

## Prevention

`a_save_while_a_file_still_uploads_waits_instead_of_being_refused` in `mailbox_pg/drafts/test.rs` fails on the old check. The browser spec now waits for the upload's save to finish (`SYNCHRONIZED`) before opening the draft elsewhere, so it covers this path on every run instead of only when the second browser was faster.

## Prior art

- #12031: Outlook drafts stopped before sending on a false outside-edit conflict; another case of the draft worker settling a benign state as a terminal outcome.
- #9284: Outlook drafts with an attachment failed on a false mailbox conflict; attachment state was compared too strictly in the same worker.
- #8462: Gmail draft moves stayed pending; transfers are the other blocker `start_delivery` checks.
