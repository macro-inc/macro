---
pr: 8413
title: "fix(email): keep attachment properties when an address is not a user id"
date: 2026-10-22
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/util/upload_attachment/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep attachment properties when an address is not a user id

[#8413](https://github.com/macro-inc/macro/pull/8413), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Email attachments are uploaded as Macro documents and then given system properties: source thread, sender, recipients and subject. `set_email_attachment_properties` parsed the sender and every To recipient as a `macro|<email>` user id with `?`, so a single unparseable header address failed the whole step. The document had already been created by then, so the result was a document with no properties at all.

Datadog, last 7 days: 395 `upload_document_attachment` error spans on `email-service` with `Failed to parse recipient email` / `Failed to parse sender email` (380 recipient, 15 sender), about 56 a day. Spans are probabilistically sampled, so this is a floor. ([traces](https://us5.datadoghq.com/apm/traces?end=1792543724437&historicalData=true&paused=true&query=status%3Aerror+%40error.message%3A%2Amacro%5C+user%5C+id%2A&start=1791938924437)). Sampled failures are addresses that Gmail headers allow but the Macro user id parser rejects: a space before the `@`, a non-ASCII local part, quoted addresses, and a doubled `@`.

Most failures come from backfill, where `backfill_attachment` sees that the document exists and returns `Ok` on any later attempt, so these documents never get their properties. Inbox-sync logs them as `Failed to upload attachment to Macro: Parse error`.

## Fix

- `services/email_service/src/util/upload_attachment.rs`: build the properties in `email_attachment_property`, which skips any address that is not a valid Macro user id and keeps source, subject and the valid addresses. Each skipped address logs a WARN with the message id but not the address, because the parse error echoes the address.
- `services/email_service/src/util/upload_attachment/test.rs`: regression tests for an invalid recipient and an invalid sender.

## How it was found

_not recorded_

## Prevention

- `cargo nextest run -p email_service --all-features`: 154 passed, including the two new tests.
- `cargo clippy -p email_service --all-features -- -Dwarnings -Dclippy::disallowed_methods` (as `just clippy`) is clean. Adding `--all-targets` reports three `sqlx::query` uses in `upsert_message/test.rs`; those come from #7889 and this PR doesn't touch them.
- `just check` passes.


<div><a href="https://cursor.com/agents/bc-667cb839-7f1d-501d-9aa8-c6bc349247d1?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-667cb839-7f1d-501d-9aa8-c6bc349247d1&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
