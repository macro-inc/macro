---
pr: 8823
title: "fix(email): cut Outlook replies at the horizontal rule"
date: 2026-10-26
area: "email"
crates:
  - "email_utils"
paths:
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/body_replyless/constants.rs"
  - "crates/email_utils/src/body_replyless/html_parser.rs"
  - "crates/email_utils/src/body_replyless/test.rs"
severity: user-facing
source: enriched
---

# fix(email): cut Outlook replies at the horizontal rule

[#8823](https://github.com/macro-inc/macro/pull/8823), merged 2026-10-26.

## Symptom

An Outlook reply could retain the quoted previous message beneath the divider.

## Root cause

The parser missed Outlook's immediate divider and reply header and found a later nested border-top quote marker.

## Fix

The HTML parser recognizes the Outlook reply header and cuts at its adjoining rule or rule wrapper. The plaintext parser recognizes the underscore divider before the From header.

## How it was found

A reported message still showed the quoted text.

## Prevention

`email_utils/src/body_replyless/test.rs` covers the Outlook reply header and divider variants.

## Prior art

None found.
