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
source: enriched
---

# fix(search): skip unknown <m-*> tags instead of failing channel message indexing

[#4219](https://github.com/macro-inc/macro/pull/4219), merged 2026-06-19.

## Symptom

Channel messages containing an unknown tag such as `<m-await>` were retried into the dead-letter queue instead of indexed. The same input could also break push notification body rendering.

## Root cause

`mention_utils/src/parse.rs` only consumed supported tags and plain text. An unknown tag caused parsing to fail and `process_channel_message_update` returned an error.

## Fix

`parse.rs` consumes unrecognized `<m-*>` tags and drops them from the resulting segments. The parser still applies the existing validation to known tags.

## How it was found

The PR records queue retries and a dead-lettered message containing `<m-await>`.

## Prevention

`rust/cloud-storage/mention_utils/src/tests.rs` adds coverage for skipping an await tag and continuing to parse ordinary text and known mentions.

## Prior art

None found.
