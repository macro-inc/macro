---
pr: 11590
title: "fix(email): bound sanitizing and reply stripping of huge email bodies"
date: 2026-11-20
area: "email"
crates:
  - "email_utils"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/Cargo.toml"
  - "crates/email_utils/src/body_replyless/html_parser.rs"
  - "crates/email_utils/src/body_replyless/test.rs"
  - "crates/email_utils/src/bounded_html.rs"
  - "crates/email_utils/src/bounded_html/test.rs"
  - "crates/email_utils/src/lib.rs"
  - "crates/email_utils/src/sanitizer.rs"
  - "crates/email_utils/src/sanitizer/test.rs"
  - "crates/email_utils/tests/text_conversion_memory.rs"
severity: user-facing
source: enriched
---

# fix(email): bound sanitizing and reply stripping of huge email bodies

[#11590](https://github.com/macro-inc/macro/pull/11590), merged 2026-11-20.

## Symptom

Sanitizing or stripping quoted content from oversized email HTML could exhaust a sync worker's memory.

## Root cause

The parsing cost followed the amplified HTML tree and serialized output, and both call sites parsed the entire body without enforcing resource bounds.

## Fix

Use the bounded HTML helpers in `email_utils/src/bounded_html.rs` and route sanitization and reply stripping through them. Clip outputs at resource limits and add the clipped-content notice to sanitized mail.

## How it was found

Measurements recorded substantial allocation and processing time in the HTML parser and serializer.

## Prevention

`crates/email_utils/src/bounded_html/test.rs` and `body_replyless/test.rs` cover bounded processing.

## Prior art

- [#11546](https://github.com/macro-inc/macro/pull/11546): It addressed a related worker memory failure in plain-text conversion.
