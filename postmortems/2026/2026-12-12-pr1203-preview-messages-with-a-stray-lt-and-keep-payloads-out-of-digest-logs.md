---
pr: 1203
title: "fix(notifications): preview messages with a stray < and keep payloads out of digest logs"
date: 2026-12-12
area: "notifications"
crates:
  - "email_formatting"
  - "model_notifications"
paths:
  - "Cargo.lock"
  - "crates/email/email_formatting/Cargo.toml"
  - "crates/email/email_formatting/src/lib.rs"
  - "crates/email/email_formatting/src/test.rs"
  - "crates/notifications/model_notifications/Cargo.toml"
  - "crates/notifications/model_notifications/src/metadata.rs"
  - "crates/notifications/model_notifications/src/metadata/test.rs"
severity: user-facing
source: written
---

# fix(notifications): preview messages with a stray < and keep payloads out of digest logs

[#1203](https://github.com/macro-inc/macro-internal/pull/1203).

## Symptom

Email digests silently left out channel messages containing a bare `<` (such
as "use <name> here") and counted them as "more notifications"; the same
messages sent no push alert. Each failure logged an error carrying the whole
notification row, owner email and message text included.

## Root cause

`parse_message_plain_text` used the strict `ParsedXmlText::parse`, which fails
("Eof") on a `<` that opens no tag. `NotifPreview::new` was
`#[tracing::instrument(err)]` without `skip`, so its span recorded the row by
`Debug`, and the deserialize error log printed the error's `Debug`.

## Fix

Fall back to `ParsedXmlText::parse_lenient` when the strict parse fails,
logging only the content length. The digest span records only the notification
id and event type; its error logs name the notification id and error kind.

## How it was found

Error logs in production, then code reading of the digest path.

## Prevention

Tests for a channel body with a stray `<` (with and without a mention) and for
a digest batch rendering it with no "more notifications" line.

## Prior art

[#11278](https://github.com/macro-inc/macro/pull/11278) (fix(search): index agent-session links and mentions as the text they
show) added `parse_lenient` for text that need not be valid markup; message
previews now use it as the fallback too.
