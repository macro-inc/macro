---
pr: 1299
title: "fix(core): fix non-reactive tab title on list and channel, fix channel rename"
date: 2026-02-03
area: "core"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitLabel.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
  - "js/app/packages/service-clients/service-storage/util/refetchResources.ts"
severity: user-facing
source: enriched
---

# fix(core): fix non-reactive tab title on list and channel, fix channel rename

[#1299](https://github.com/macro-inc/macro/pull/1299), merged 2026-02-03.

## Symptom

The split tab title could remain stale when the displayed label changed or the split showed the entity list.

## Root cause

The list and split label components did not update the split handle's display name reactively.

## Fix

`SplitLabel.tsx` copies the current label into the handle in an effect, and `Soup.tsx` clears the display name when showing the list. `refetchResources.ts` also invalidates channel detail and list queries for channel changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#618](https://github.com/macro-inc/macro/pull/618): Fixed reactive channel query updates when a channel was renamed.
