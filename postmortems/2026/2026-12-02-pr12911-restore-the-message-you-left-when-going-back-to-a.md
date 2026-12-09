---
pr: 12911
title: "fix(channels): restore the message you left when going Back to a channel"
date: 2026-12-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-frame-close.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx"
severity: user-facing
source: enriched
---

# fix(channels): restore the message you left when going Back to a channel

[#12911](https://github.com/macro-inc/macro/pull/12911), merged 2026-12-02.

## Symptom

Going Back to a channel could open at the latest messages instead of the reader's previous position.

## Root cause

The channel mounted before `layoutManager.ts` mirrored the router's navigation cause onto the split. It saw a fresh navigation and ignored the saved scroll snapshot.

## Fix

Have split handles read the cause directly from the router and remove the mirrored field. Channel restoration can distinguish Back and Forward during mount.

## How it was found

A browser reproduction showed a valid saved anchor discarded because the channel observed a fresh navigation.

## Prevention

Add mount-time navigation cause coverage in `components/app/split-layout/tests/view-restoration.test.tsx`.

## Prior art

- [#12510](https://github.com/macro-inc/macro/pull/12510): Earlier attempt to restore a channel's scroll position on history navigation.
