---
pr: 4786
title: "fix(soup): hydrate tags on call records in the soup feed"
date: 2026-07-13
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(soup): hydrate tags on call records in the soup feed

[#4786](https://github.com/macro-inc/macro/pull/4786), merged 2026-07-13.

## Symptom

Call records in the entity feed lacked tag chips and could not match client-side tag filters.

## Root cause

The call service returned foreign entities that bypassed the native `populate_properties` step.

## Fix

`crates/soup/src/domain/service.rs` calls `populate_properties` for the fetched call items before merging them into the feed. The call rows now carry their entity properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4703](https://github.com/macro-inc/macro/pull/4703): This change follows up on that work by hydrating call properties.
