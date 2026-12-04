---
pr: 3507
title: "fix(search): apply role filter inside each per-term has_child clause for chats"
date: 2026-05-22
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/chats.rs"
severity: user-facing
source: backfilled
---

# fix(search): apply role filter inside each per-term has_child clause for chats

[#3507](https://github.com/macro-inc/macro/pull/3507), merged 2026-05-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Same logical fix that landed for call records' speaker_id on PR #3499: chat role was applied as a standalone has_child filter, so it only required some message in the chat to be from the requested role. The per-term has_child clauses could then match messages from anyone. Now the role constraint lives inside each term's has_child so the matched message itself must be from the requested role.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
