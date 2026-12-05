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
source: enriched
---

# fix(email): preserve button styling in sanitized HTML emails

[#2294](https://github.com/macro-inc/macro/pull/2294), merged 2026-03-31.

## Symptom

Button-like links in sanitized HTML email lost their font sizing, line height, or font weight.

## Root cause

`get_safe_css_properties` in `sanitizer.rs` omitted the `font` shorthand. The font normalization rule in `EmailMessageBody.tsx` also overrode sizing on styled links.

## Fix

`sanitizer.rs` allows the `font` shorthand. `EmailMessageBody.tsx` marks anchors with a background color and their descendants, then excludes the marked elements from the font normalization override.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#655](https://github.com/macro-inc/macro/pull/655): Earlier fix for preserving styles in HTML email rendering.
