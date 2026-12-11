---
pr: 941
title: "fix(email): tell every open tab about a label changed in Macro"
date: 2026-12-11
area: "email"
crates:
  - "email_outbound"
  - "email_core"
  - "email_e2e"
  - "gmail_emulator"
  - "web"
paths:
  - "postmortems/2026/2026-12-11-pr941-tell-every-open-tab-about-a-label-changed-in-macro.md"
  - "apps/web/src/lib/queries/email/sync.ts"
  - "crates/email/email/core/src/mailbox/label_catalog_look.rs"
  - "crates/email/email/outbound/src/mailbox_pg/label_refresh.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settings.rs"
  - "crates/testing/email_e2e/AGENTS.md"
  - "crates/testing/email_e2e/coverage/checks.tsv"
  - "crates/testing/email_e2e/coverage/proofs.tsv"
  - "crates/testing/email_e2e/tests/state_labels.rs"
  - "crates/testing/gmail_emulator/src/lib.rs"
  - "crates/testing/gmail_emulator/src/mailbox.rs"
  - "crates/testing/gmail_emulator/src/test/push.rs"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-11-pr916-read-gmail-s-labels-again-when-someone-looks-at-them.md"
severity: user-facing
source: written
---
# fix(email): tell every open tab about a label changed in Macro

[#941](https://github.com/macro-inc/macro-internal/pull/941), opened 2026-12-11.

## Symptom

A Gmail label or Outlook category created, renamed or deleted from Macro's Labels dialog showed only in the tab that made the change. The owner's other tabs and every delegate's tabs kept the old list (a new label missing, a renamed one under its old name, a deleted one still listed) for minutes, until a reload or a label reader turning on after its five-minute window.

## Root cause

The Labels dialog's writes (`store_label`, `queue_label_creation`, `delete_label`, and the rename's `publish_label_refresh_in`) committed only a `link_changed` projection event, which the projection ignores. Only changes found at the provider sent `label_catalog_updated` to the owner and delegates: Gmail's catalog refresh directly, Outlook's category sync through `label_catalog_changed`. Gmail's own notification of the change then found the stored catalog already up to date and announced nothing, so nothing else told the other tabs.

## Fix

Each of those writes also commits `label_catalog_changed` in its own transaction: an Outlook create when the row is new, a Gmail create always (it can rename a stored label whose name Gmail changed inside the refresh window), delete at once (the label list already hides a label being deleted), rename once when the new name is published.

## How it was found

A dev walk of the Gmail label look, with a delegate's tab and a second owner tab open: a rename made in Macro was still missing from the delegate's sidebar and `label:` suggestions six minutes later.

## Prevention

- Email e2e scenarios for Gmail and Outlook delegate the inbox and check that a create, a rename (Gmail) and a delete in Macro each tell the owner and the delegate exactly once, with the catalog window held so the provider's notification can't do it. With the new `label_catalog_changed` calls taken out both failed at the create; with only the rename's and the delete's taken out, Gmail failed at the rename and Outlook at the delete.
- The Gmail emulator now notifies on a label created, renamed or deleted, as real Gmail does, so scenarios no longer assume a provider-side label change arrives silently.

## Prior art

- [#810](https://github.com/macro-inc/macro-internal/pull/810): made provider labels editable from the Labels dialog, adding these writes with only `link_changed`.
- [#899](https://github.com/macro-inc/macro-internal/pull/899): the `label_catalog_changed` event and its announcement to every viewer of the inbox, for Outlook categories found by the sync.
- [#916](https://github.com/macro-inc/macro-internal/pull/916): the label look and the Gmail delegate announcement; its premise that Gmail pushes nothing for a label change is corrected here.
- [#13798](https://github.com/macro-inc/macro/pull/13798): another link-state change announced to the owner and delegates through the projection.
