---
pr: 9148
title: "fix(email): keep the reply when the attribution shares its element"
date: 2026-10-29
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

# fix(email): keep the reply when the attribution shares its element

[#9148](https://github.com/macro-inc/macro/pull/9148), merged 2026-10-29.

## Symptom

Email previews could show the entire quoted thread or leave the attribution line in an otherwise trimmed reply.

## Root cause

The splitter cut at the containing element even when it also held reply text. The attribution matching did not handle the narrow nonbreaking space before AM or PM.

## Fix

Split at the precise text-node offset in the `body_replyless` utility and fall back when the cut would be empty. Update the attribution pattern for Unicode whitespace.

## How it was found

_not recorded_

## Prevention

Added shared-node and attribution cases in `email_utils/src/body_replyless/test.rs`.

## Prior art

- [#8823](https://github.com/macro-inc/macro/pull/8823): Adjusted reply quote splitting for mail with a horizontal-rule separator.
