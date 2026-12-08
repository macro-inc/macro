---
pr: 778
title: "fix: sort channel first iff name match"
date: 2026-01-05
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
severity: user-facing
source: enriched
---

# fix: sort channel first iff name match

[#778](https://github.com/macro-inc/macro/pull/778), merged 2026-01-05.

## Symptom

Channels could outrank other search results even when the query matched only message content.

## Root cause

The `channelsFirst` comparator in `sortEntitiesForSearch` prioritized channel type without checking `search.nameHighlight`.

## Fix

`UnifiedInfiniteList.tsx` promotes a channel ahead of a non-channel only if the channel has a name highlight. The local-first comparator handles ties.

## How it was found

The PR body describes checking the order of name matches and other channel matches.

## Prevention

No new regression test added.

## Prior art

- [#316](https://github.com/macro-inc/macro/pull/316): Fixed search result ordering in the same unified list.
