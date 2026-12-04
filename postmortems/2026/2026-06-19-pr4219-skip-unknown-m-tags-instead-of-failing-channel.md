---
pr: 4219
title: "fix(search): skip unknown <m-*> tags instead of failing channel message indexing"
date: 2026-06-19
area: "search"
crates: []
paths:
  - "rust/cloud-storage/mention_utils/src/parse.rs"
  - "rust/cloud-storage/mention_utils/src/tests.rs"
severity: user-facing
source: backfilled
---

# fix(search): skip unknown <m-*> tags instead of failing channel message indexing

[#4219](https://github.com/macro-inc/macro/pull/4219), merged 2026-06-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A channel message containing an `<m-await>` node (or any unknown `<m-*>` tag) failed to parse in `mention_utils`, so `process_channel_message_update` returned `Err` and the SQS message was retried into the DLQ instead of being indexed. This skips unrecognized `<m-*>` tags during parsing while leaving recognized tags, malformed-JSON cases, and stray `<` exactly as before; it also fixes the same failure in push-notification body rendering, which shares the parser.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/mention_utils/src/tests.rs`

## Prior art

_not recorded_
