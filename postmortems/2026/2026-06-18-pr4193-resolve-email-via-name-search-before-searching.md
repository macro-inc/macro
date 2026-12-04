---
pr: 4193
title: "fix(ai): resolve email via name search before searching emails (macro-1915)"
date: 2026-06-18
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/prompt/src/tool_usage.rs"
  - "rust/cloud-storage/prompt/tests/compose.rs"
severity: user-facing
source: enriched
---

# fix(ai): resolve email via name search before searching emails (macro-1915)

[#4193](https://github.com/macro-inc/macro/pull/4193), merged 2026-06-18.

## Symptom

The assistant missed emails to or from a person when it searched by display name alone.

## Root cause

The tool guidance did not direct the model to resolve an address before content search. A display-name query only matched messages with that literal name on an address.

## Fix

The tool-usage prompt now directs a name lookup first and a quoted-address `ContentSearch` second. It keeps a name search as the fallback when address resolution fails.

## How it was found

_not recorded_

## Prevention

`prompt/tests/compose.rs` updates the rendered-prompt assertion for the new guidance.

## Prior art

None found.
