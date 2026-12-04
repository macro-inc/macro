---
pr: 11522
title: "fix(search): log each repair page's gone chat messages"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/domain/chat_message_repair.rs"
  - "services/search_processing_service/src/domain/chat_message_repair/test.rs"
severity: user-facing
source: enriched
---

# fix(search): log each repair page's gone chat messages

[#11522](https://github.com/macro-inc/macro/pull/11522), merged 2026-11-19.

## Symptom

A deleted-chat repair dry run found gone messages, but traces retained too few pages to inspect the sample.

## Root cause

`chat_message_repair.rs` put the sample of gone messages only on each repair-page span.

## Fix

Pages with gone messages emit an info event with the job, mode, counts, and a bounded sample of message identifiers. The service README also updates its dry-run gateway recipe.

## How it was found

A dev dry run showed that too few repair-page spans were retained.

## Prevention

The diff updates `services/search_processing_service/src/domain/chat_message_repair/test.rs`.

## Prior art

- [#11488](https://github.com/macro-inc/macro/pull/11488): Introduced the deleted-chat message repair job.
