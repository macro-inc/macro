---
pr: 11136
title: "fix(sdk): search channel names on the server"
date: 2026-11-18
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/channels/namespace.test.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/sdk/src/entities/search/exclusions.ts"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: enriched
---

# fix(sdk): search channel names on the server

[#11136](https://github.com/macro-inc/macro/pull/11136), merged 2026-11-18.

## Symptom

SDK channel name search could issue more than 150 list requests for users with many memberships, even when nothing matched.

## Root cause

`ChannelNamespace.search` paged every membership and matched names in the SDK instead of using the viewer-scoped server search.

## Fix

`namespace.ts` delegates nonempty name searches to `Channel.search`. `channel.ts` scopes unified search to channels, while an empty term can still use list.

## How it was found

A sampled agent execution made 765 membership list requests for five search terms, and a fake transport reproduced the extra calls.

## Prevention

`packages/sdk/src/entities/channels/namespace.test.ts` asserts server-side search without membership pagination.

## Prior art

- [#9466](https://github.com/macro-inc/macro/pull/9466): Earlier change that paged all memberships for SDK channel search.
