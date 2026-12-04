---
pr: 11595
title: "fix(email): bound HTML-to-text conversion by what html5ever builds"
date: 2026-11-20
area: "email"
crates:
  - "email_utils"
paths:
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/body_parsed.rs"
  - "crates/email_utils/src/body_parsed/test.rs"
  - "crates/email_utils/src/bounded_html.rs"
  - "crates/email_utils/src/bounded_html/test.rs"
  - "crates/email_utils/src/sanitizer/test.rs"
  - "crates/email_utils/tests/text_conversion_memory.rs"
severity: user-facing
source: enriched
---

# fix(email): bound HTML-to-text conversion by what html5ever builds

[#11595](https://github.com/macro-inc/macro/pull/11595), merged 2026-11-20.

## Symptom

Converting HTML email to text could consume excessive memory and CPU even for small bodies.

## Root cause

The input byte limit did not bound the parse tree that html5ever could construct before text rendering.

## Fix

Parse through `bounded_html::parse_document_for_text` with a node limit and pass the serialized bounded tree to html2text. Keep the existing table and prefix limits.

## How it was found

Memory and runtime measurements showed the parse could expand far beyond its input size.

## Prevention

Added parser and conversion coverage in `email_utils/src/bounded_html/test.rs` and `email_utils/tests/text_conversion_memory.rs`.

## Prior art

- [#11546](https://github.com/macro-inc/macro/pull/11546): Added byte, table, and prefix limits for the same email text conversion.
