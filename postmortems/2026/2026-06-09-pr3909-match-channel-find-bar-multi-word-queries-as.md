---
pr: 3909
title: "fix(search): match channel find-bar multi-word queries as exact phrase"
date: 2026-06-09
area: "search"
crates: []
paths:
  - "js/app/packages/channel/Channel/create-channel-find-bar.ts"
  - "rust/cloud-storage/search_service/src/api/search/channel.rs"
severity: user-facing
source: enriched
---

# fix(search): match channel find-bar multi-word queries as exact phrase

[#3909](https://github.com/macro-inc/macro/pull/3909), merged 2026-06-09.

## Symptom

Multi-word channel find queries containing a word shorter than three characters could return no results.

## Root cause

`create-channel-find-bar.ts` sent every query as `partial`, and `search_service/src/api/search/channel.rs` split input on whitespace, exposing short words to term filtering.

## Fix

The find bar sends `exact` for multi-word input and `partial` for single words. The channel search handler keeps exact input as one phrase and splits other match types into terms.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
