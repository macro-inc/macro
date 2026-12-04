---
pr: 8338
title: "fix(email): send content-length on bodyless outlook graph writes"
date: 2026-10-20
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: enriched
---

# fix(email): send content-length on bodyless outlook graph writes

[#8338](https://github.com/macro-inc/macro/pull/8338), merged 2026-10-20.

## Symptom

Outlook sends returned 411 Length Required and were marked `send_rejected`. The underlying Graph response was missing from worker diagnostics.

## Root cause

`reqwest` omitted `Content-Length` from the bodyless send POST. The Outlook transport discarded provider error details when mapping the failure.

## Fix

Set `Content-Length: 0` for bodyless POST and PATCH requests in `email_api_client`'s Outlook `transport.rs`. Log bounded provider diagnostics for rejected writes.

## How it was found

A teammate reproduced the 411 with the same HTTP client and verified that the zero-length header made the send pass.

## Prevention

The Outlook transport tests add `bodyless_send_declares_zero_content_length`.

## Prior art

None found.
