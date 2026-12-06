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
source: enriched
---

# fix(channel): Fix reactive updates to channel query data when renaming

[#618](https://github.com/macro-inc/macro/pull/618), merged 2025-12-15.

## Symptom

Renaming a channel did not update its name in the open channel's top bar.

## Root cause

The top bar in `block-channel/component/Top.tsx` read `channelStore`, apart from the cache used by the rename mutation.

## Fix

The channel block and top bar read from `useChannelQuery` on the shared query client. `RenameView.tsx` applies an optimistic channel-name update to that cache.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
