---
pr: 11437
title: "fix(email): import Outlook messages whose isRead or isDraft is null"
date: 2026-11-19
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/src/outbound/outlook/messages.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/wire.rs"
severity: user-facing
source: enriched
---

# fix(email): import Outlook messages whose isRead or isDraft is null

[#11437](https://github.com/macro-inc/macro/pull/11437), merged 2026-11-19.

## Symptom

Outlook messages with a null read or draft flag could fail decoding and never import.

## Root cause

The Graph wire model declared `is_read` and `is_draft` as plain booleans, so explicit nulls were rejected.

## Fix

Make both wire fields optional in `outlook/wire.rs` and normalize missing or null values to false in `outlook/messages.rs`. The normal decoder now accepts those messages.

## How it was found

The sync failure named an unexpected value at `isRead`, and a fixture with null states reproduced it.

## Prevention

Add null, missing, and true field coverage in `crates/email_api_client/src/outbound/outlook/test.rs`.

## Prior art

- [#10685](https://github.com/macro-inc/macro/pull/10685): Earlier Outlook import fix for nullable address fields.
