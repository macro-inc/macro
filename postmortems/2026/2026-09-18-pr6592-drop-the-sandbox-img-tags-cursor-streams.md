---
pr: 6592
title: "fix(cursor): drop the sandbox <img> tags Cursor streams"
date: 2026-09-18
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/domain/inline_image.rs"
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/journal/test.rs"
  - "crates/cursor_cloud_agents/src/domain/mod.rs"
severity: user-facing
source: enriched
---

# fix(cursor): drop the sandbox <img> tags Cursor streams

[#6592](https://github.com/macro-inc/macro/pull/6592), merged 2026-09-18.

## Symptom

Agent transcripts showed literal screenshot markup in the answer and later showed the
actual uploaded image.

## Root cause

`ReplayMachine` forwarded sandbox-local image tags as prose deltas even though the
artifact collector separately rehosted the images.

## Fix

`crates/cursor_cloud_agents/src/domain/inline_image.rs` buffers potential image tags
spanning chunks and drops sandbox-local sources. `domain/journal.rs` applies the filter
to streaming and replay, flushing held prose at turn boundaries.

## How it was found

A development journal showed a literal image tag arriving in 15 deltas before the
corresponding hosted artifacts arrived.

## Prevention

`crates/cursor_cloud_agents/src/domain/journal/test.rs` covers a screenshot tag split
across deltas and release of an unclosed tag when the run ends.

## Prior art

None found.
