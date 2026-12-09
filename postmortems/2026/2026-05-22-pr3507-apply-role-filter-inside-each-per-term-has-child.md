---
pr: 3507
title: "fix(search): apply role filter inside each per-term has_child clause for chats"
date: 2026-05-22
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/chats.rs"
severity: user-facing
source: enriched
---

# fix(search): apply role filter inside each per-term has_child clause for chats

[#3507](https://github.com/macro-inc/macro/pull/3507), merged 2026-05-22.

## Symptom

Chat search could match a term in a message from the wrong role despite a role filter.

## Root cause

`ChatQueryBuilder` in `opensearch_client/src/search/chats.rs` put the role in a separate `has_child` clause. One child could satisfy the role while another satisfied the term.

## Fix

Combine the role and term in each term's child query. Both conditions must now match the same message.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3499](https://github.com/macro-inc/macro/pull/3499): It made the same correction for speaker filters on call record search.
