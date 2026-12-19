---
pr: 15012
title: "fix(channels): hide the phone New button while a channel loads"
date: 2026-12-19
area: "channels"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ChannelLoading.tsx"
  - "apps/web/tests/functional/channel-loading-chrome.spec.ts"
  - "apps/web/tests/functional/channel-loading-chrome/fixture.tsx"
  - "apps/web/tests/functional/channel-loading-chrome/index.html"
  - "apps/web/tests/functional/vite.config.ts"
severity: user-facing
source: written
---

# fix(channels): hide the phone New button while a channel loads

[#15012](https://github.com/macro-inc/macro/pull/15012).

## Symptom

On a phone, opening a channel showed a **+ New** button between the loading skeleton's composer and the dock. It pushed the skeleton up and vanished as soon as the channel loaded.

## Root cause

The floating `accessory` region above the dock shows its highest-priority contributor. A loaded channel's composer claims it at priority 0, replacing the page's New button (`MobilePageActionRow`, priority -1). `ChannelLoading` drew its composer placeholder in the page and claimed nothing, so the New button held the slot until the real composer mounted. #14127 swapped the centered spinner for a skeleton with a composer placeholder, which made the overlap visible.

## Fix

On touch, `ChannelLoading` claims the `accessory` region with a zero-height placeholder, as CRM views already claim it while they load, so the New button never shows while a channel loads. The placeholder keeps the region displayed, so the floating chrome spaces it from the dock as it spaces a composer, and the skeleton's composer ends where the real one lands whether the dock is at the bottom or on the side. A channel in a call's panel keeps its composer in place, so its skeleton (`inPlace`) leaves the region alone.

## How it was found

Internal report with a phone screenshot of a loading channel.

## Prevention

`apps/web/tests/functional/channel-loading-chrome.spec.ts` mounts `ChannelLoading`, a priority -1 New button, a dock and `FloatRegionHost` on a touch phone viewport. It checks that New leaves in the same update the skeleton mounts, and that the skeleton's composer ends where a floated composer does with the dock at the bottom and on the side. A call panel's skeleton keeps New. The spec fails against the old skeleton, and against a fixed bottom gap on the side dock.

## Prior art

- [#14396](https://github.com/macro-inc/macro/pull/14396) `postmortems/2026/2026-12-06-pr14396-contextual-mobile-create-button-across-crm-views.md`: the same fallback bled through on CRM views. The fix there claimed the `accessory` slot empty while views load.
- [#14127](https://github.com/macro-inc/macro/pull/14127): the skeleton that made the overlap visible.
