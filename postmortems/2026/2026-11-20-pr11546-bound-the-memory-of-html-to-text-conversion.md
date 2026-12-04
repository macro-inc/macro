---
pr: 11546
title: "fix(email): bound the memory of HTML-to-text conversion"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_e2e"
  - "email_utils"
paths:
  - "crates/email/src/domain/service/signature.rs"
  - "crates/email_e2e/tests/search.rs"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/body_parsed.rs"
  - "crates/email_utils/src/body_parsed/test.rs"
  - "crates/email_utils/tests/text_conversion_memory.rs"
severity: user-facing
source: enriched
---

# fix(email): bound the memory of HTML-to-text conversion

[#11546](https://github.com/macro-inc/macro/pull/11546), merged 2026-11-20.

## Symptom

Email workers ran out of memory soon after startup, leaving reduced sync capacity.

## Root cause

`email_utils::body_parsed` used unbounded table layout in HTML-to-text conversion, permitting disproportionate allocation from message content.

## Fix

`crates/email_utils/src/body_parsed.rs` uses raw table rendering and bounds the input and structure processed by the converter. Unsupported conversions return no parsed body.

## How it was found

The PR body records worker OOM kills and local memory measurements of the converter.

## Prevention

`crates/email_utils/src/body_parsed/test.rs` and `tests/text_conversion_memory.rs` cover bounded conversion, and `crates/email_e2e/tests/search.rs` updates search coverage.

## Prior art

None found.
