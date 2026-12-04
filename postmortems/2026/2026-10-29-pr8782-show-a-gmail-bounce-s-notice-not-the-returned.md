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
source: enriched
---

# fix(email): show a Gmail bounce's notice, not the returned original

[#8782](https://github.com/macro-inc/macro/pull/8782), merged 2026-10-29.

## Symptom

A delivery failure notice could show the sender's original email body instead of the reason it bounced.

## Root cause

In `parse_gmail_payload`, the MIME traversal considered body parts inside an attached `message/rfc822` message and selected its HTML over the outer plain-text report.

## Fix

Track whether each part is inside a wrapped message. Skip those parts for body extraction while continuing to collect attachment metadata.

## How it was found

_not recorded_

## Prevention

`crates/email_api_client/src/outbound/gmail/convert/payload/test.rs` adds `a_bounce_reads_as_its_report_not_the_returned_original`.

## Prior art

None found.
