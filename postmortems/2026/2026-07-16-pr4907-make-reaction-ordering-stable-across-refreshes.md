---
pr: 4907
title: "fix(channels): make reaction ordering stable across refreshes"
date: 2026-07-16
area: "channels"
crates:
  - "channels"
paths:
  - "Cargo.lock"
  - "crates/channels/Cargo.toml"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
severity: user-facing
source: enriched
---

# fix(channels): make reaction ordering stable across refreshes

[#4907](https://github.com/macro-inc/macro/pull/4907), merged 2026-07-16.

## Symptom

Reaction pills under a channel message could change order on refresh with no new reactions.

## Root cause

`get_reactions_batch` in `pg_channels_repo.rs` read rows in creation order but grouped emoji in a `HashMap` whose iteration order was unstable.

## Fix

`get_reactions_batch` uses an `IndexMap` for emoji groups. This retains the first reaction order from the query.

## How it was found

A report described reaction pills changing order across refreshes.

## Prevention

`crates/channels/src/outbound/pg_channels_repo/tests.rs` extends `reactions_grouped_by_emoji` to assert first-reaction order.

## Prior art

None found.
