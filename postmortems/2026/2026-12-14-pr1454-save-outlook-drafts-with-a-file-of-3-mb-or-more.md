---
pr: 1454
title: "fix(email): save Outlook drafts with a file of 3 MB or more"
date: 2026-12-14
area: "email"
crates:
  - "email_core"
  - "email_outbound"
  - "email_api_client_core"
  - "email_api_client_outbound"
  - "imap_engine_core"
  - "outlook_emulator"
  - "email_e2e"
  - "email_service"
paths:
  - "crates/email/email/core/src/mailbox/drafts.rs"
  - "crates/email/email/core/src/mailbox/drafts/models.rs"
  - "crates/email/email/core/src/mailbox/drafts/ports.rs"
  - "crates/email/email/core/src/mailbox/drafts/test.rs"
  - "crates/email/email/core/src/mailbox/telemetry.rs"
  - "crates/email/email/outbound/src/mailbox_pg/drafts/test/outlook_changes.rs"
  - "crates/email/email_api_client/core/src/models/draft.rs"
  - "crates/email/email_api_client/core/src/ports/mailbox.rs"
  - "crates/email/email_api_client/core/src/service/mailbox/drafts.rs"
  - "crates/email/email_api_client/outbound/src/outlook/drafts.rs"
  - "crates/email/email_api_client/outbound/src/outlook/drafts/test.rs"
  - "crates/email/email_api_client/outbound/src/outlook/transport.rs"
  - "crates/email/imap_engine/core/src/inbound_ports.rs"
  - "crates/email/imap_engine/core/src/models.rs"
  - "crates/email/imap_engine/core/src/service.rs"
  - "crates/email/imap_engine/core/src/service/inbound.rs"
  - "crates/email/imap_engine/core/src/service/sync.rs"
  - "crates/testing/email_e2e/coverage/entrypoints.tsv"
  - "crates/testing/email_e2e/coverage/functions.toml"
  - "crates/testing/outlook_emulator/src/fault.rs"
  - "crates/testing/outlook_emulator/src/graph.rs"
  - "crates/testing/outlook_emulator/src/graph/uploads.rs"
  - "crates/testing/outlook_emulator/src/test/drafts.rs"
  - "services/email_service/src/outbound/email_api/imap/drafts.rs"
  - "services/email_service/src/outbound/email_api/imap/fake.rs"
  - "services/email_service/src/outbound/email_api/microsoft/drafts.rs"
  - "postmortems/2026/2026-12-14-pr1454-save-outlook-drafts-with-a-file-of-3-mb-or-more.md"
severity: user-facing
source: written
---

# fix(email): save Outlook drafts with a file of 3 MB or more

[#1454](https://github.com/macro-inc/macro-internal/pull/1454).

## Symptom

An Outlook draft with a file of 3 MB or more never saved, so it could not be
sent, whether a person or an agent wrote it. Smaller files saved normally.

## Root cause

Graph takes files of 3 MB or more through an upload session: a preauthorized
URL that accepts byte ranges. Before every range the draft worker sent a GET to
that URL to read the session's progress, and failed the step when it did not
succeed. Microsoft documents no status read on an Outlook upload session (only
OneDrive's has one), and Graph refused it every time with HTTP 405
`ErrorInvalidRequest` (measured on dev on 2026-12-14), so no range was ever
sent. Behind it was a second fault: a range reply names `ExpirationDateTime` in
PascalCase, which the camelCase parser refused, so even an accepted range would
have failed the step.

## Fix

The worker no longer reads the session's progress. Each range starts where the
session's creation or its last accepted range said, and the status read is gone
from every layer and from the Outlook emulator. Range replies are read in either
casing. A crash between a range and saving its reply leaves the offset behind,
and Microsoft refuses a range it already has, so a refused range from a session
that has accepted bytes, a lost session or an expired one starts a fresh
session before the last range, at most three times per file. The last range
still waits for the attachment instead of uploading a second copy.

## How it was found

A user report, reproduced on dev with a 3.5 MB file: the step's trace showed
the GET failing and no PUT sent. Reading a real range reply showed the casing.

## Prevention

The emulator now offers no status read, as Microsoft documents none, answers
range replies in Microsoft's casing, and answers a repeated range with 416, as
Microsoft's OneDrive upload guide documents (assumed to hold for Outlook; not
measured). Tests drive a 3.5 MB draft and a
lost range reply through the real draft worker, database and emulator to a sent
message whose file matches byte for byte.

## Prior art

- #14445: a draft with a file still uploading was refused at delivery; the
  upload path had no end-to-end test through the real draft step until then.
- #8789: a Graph refusal folded into invalid content hid its status and code;
  the provider's answer is now on the draft step span.
- #8338 and #11572: real Graph refused a request shape the tests never sent
  (a bodyless POST without Content-Length); here a status read Graph doesn't
  offer and a reply casing the tests never sent.
