---
pr: 8782
title: "fix(email): show a Gmail bounce's notice, not the returned original"
date: 2026-10-29
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/src/outbound/gmail/convert/payload.rs"
  - "crates/email_api_client/src/outbound/gmail/convert/payload/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): show a Gmail bounce's notice, not the returned original

[#8782](https://github.com/macro-inc/macro/pull/8782), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

When a server rejects a Gmail user's message after accepting it, it sends back a delivery report. The report holds a short notice, a machine-readable status and the original message. Many servers, Postfix among them, write the notice as plain text only. Macro took the first HTML part anywhere in the message tree, so it rendered the original's HTML and the user saw their own email instead of the notice. Gmail web shows the notice.

Bounces already join the original thread on both providers. Gmail's own mailer-daemon reports and Exchange reports already render correctly.

## Fix

`parse_gmail_payload` walks the MIME tree with a flag that turns on below any `message/rfc822` part. Body text and HTML come only from parts where the flag is off. Attachment collection ignores the flag, so attachment facts and the thread paperclip don't move.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
