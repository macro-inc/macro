---
pr: 618
title: "fix(channel): Fix reactive updates to channel query data when renaming"
date: 2025-12-15
area: "channel"
crates: []
paths:
  - "js/app/packages/app/component/EntityModal/RenameView.tsx"
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/block-channel/definition.ts"
  - "js/app/packages/macro-entity/src/queries/client.ts"
  - "js/app/packages/queries/channel/channel.ts"
  - "js/app/packages/queries/channel/keys.ts"
  - "js/app/packages/queries/utils.ts"
severity: user-facing
source: backfilled
---

# fix(channel): Fix reactive updates to channel query data when renaming

[#618](https://github.com/macro-inc/macro/pull/618), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This fixes the issue with renaming a channel not reactively updating the name in the top bar by changing the channel block to use tanstack query for data fetching.

In addition, this PR:
- Changes the `queryClient` exported from `@macro-entity/src/queries/client.ts` to use the `queryClient` from `@queries/client`. Just a reexport so that we can have one `queryClient` for all queries. Still need to remove usage of `queryClient` from `@macro-entity`
- Adds query options, functions, and keys to the `queries` package for channel data fetching
- Updates the `MutationCallbacks` type to derive the type from `MutationOptions`
- Updates `withCallbacks` to pass all args forward to respective callbacks

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
