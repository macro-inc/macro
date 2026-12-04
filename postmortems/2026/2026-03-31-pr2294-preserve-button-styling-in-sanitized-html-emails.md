---
pr: 2294
title: "fix(email): preserve button styling in sanitized HTML emails"
date: 2026-03-31
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "rust/cloud-storage/email_service/src/convert/sanitizer.rs"
severity: user-facing
source: backfilled
---

# fix(email): preserve button styling in sanitized HTML emails

[#2294](https://github.com/macro-inc/macro/pull/2294), merged 2026-03-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add `font` CSS shorthand to the email sanitizer allowlist — it was being stripped, causing buttons (e.g. Google Sheets "Open", DocuSign "Review Document") to lose their `font-size`, `line-height`, and `font-weight`
- Exclude button-like anchor elements (those with `background-color`) from the personal email font normalization override, which was overriding button `font-size` and `line-height` with `inherit`/`1.5` via `!important`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
