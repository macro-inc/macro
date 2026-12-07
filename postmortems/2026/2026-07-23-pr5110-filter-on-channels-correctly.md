---
pr: 5110
title: "fix(search): filter on channels correctly"
date: 2026-07-23
area: "search"
crates:
  - "search_service"
paths:
  - "crates/search_service/src/api/search/channel.rs"
severity: user-facing
source: enriched
---

# fix(search): filter on channels correctly

[#5110](https://github.com/macro-inc/macro/pull/5110), merged 2026-07-23.

## Symptom

Channel search could ignore filters used to determine the matching channel set.

## Root cause

`channel.rs` passed the request's `filters.channel_ids` directly to the search query.

## Fix

The handler first resolves matching IDs with `simple_channel::filter_channels`. It returns an empty response for an empty set and searches only the resolved IDs otherwise.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
