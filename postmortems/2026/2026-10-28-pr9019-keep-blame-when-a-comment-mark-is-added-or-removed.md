---
pr: 9019
title: "fix(sync-service): keep blame when a comment mark is added or removed"
date: 2026-10-28
area: "sync-service"
crates:
  - "sync-service"
paths:
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
severity: user-facing
source: enriched
---

# fix(sync-service): keep blame when a comment mark is added or removed

[#9019](https://github.com/macro-inc/macro/pull/9019), merged 2026-10-28.

## Symptom

The Markdown blame tooltip could attribute text to the person who added or removed a comment.

## Root cause

The Lexical mirror rewrote text containers when it wrapped or unwrapped a comment mark. `touched_lexical_ids` treated that structural rewrite as an edit to the text.

## Fix

`services/sync-service/src/state.rs` detects comment-node insertion or deletion in imported operations and skips blame for those updates. Ordinary updates still resolve touched containers to their node IDs.

## How it was found

_not recorded_

## Prevention

`services/sync-service/src/state/test.rs` adds comment-mark blame coverage.

## Prior art

- [#8254](https://github.com/macro-inc/macro/pull/8254): Changed blame tracking to use imported operation spans.
