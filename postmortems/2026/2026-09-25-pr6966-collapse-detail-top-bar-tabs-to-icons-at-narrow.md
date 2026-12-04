---
pr: 6966
title: "fix(channels): collapse detail top bar tabs to icons at narrow widths"
date: 2026-09-25
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/block-channel/component/Top.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/channel-tab-icons.tsx"
  - "apps/web/src/features/inbox-view/components/InboxEntityDetailRouteView.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): collapse detail top bar tabs to icons at narrow widths

[#6966](https://github.com/macro-inc/macro/pull/6966), merged 2026-09-25.

## Symptom

Since #6762 the shared `ChannelDetail` top bars (Channels workspace, Home inline detail, entity detail) render the tab strip straight into `ViewShell.TopBar` with no overflow handling. The legacy split header collapsed the tabs to icons through the split panel's priority collapser, but that collapser measures the split header, so nothing fired for the new top bars: a narrow pane kept the full `Messages / Attachments / Calls / Participants` labels and overflowed.

## Root cause

_not recorded_

## Fix

- `ChannelDetailTopBar` now owns a `PriorityCollapseController` and wraps its leading content + tabs in the same `PriorityCollapseOverflowSensor` the split header and preview frame use (`truncateAsLastResort`, so the title ellipsizes only after the tabs have given up their labels). The bar uses `py-0` so the clipping sensor spans the full 48px height; with the default `py-3` the ~30px tab track was cut off top and bottom.
- `ChannelDetailTabs` takes an optional `collapser` and registers as priority 1; when collapsed it swaps labels for icons (with a `title` tooltip).
- New `useRegisterPriorityCollapseItem(collapser, input)` in `layoutUtils.ts`: the headless version of the split-bound hook, which now delegates to it.
- `InboxEntityDetailRouteView` reuses `ChannelDetailTopBar` with its breadcrumbs as the new `leading` slot instead of hand-composing a bar without a collapser.
- `CHANNEL_TAB_ICONS` moved from `block-channel/Top.tsx` to `channel/Channel/channel-tab-icons.tsx` with a shared `toIconTabItems` helper, so the channel feature no longer needs to reach into `block-channel`.

## How it was found

_not recorded_

## Prevention

- `bunx tsc --noEmit`, `just check` (biome, oxlint, ast-grep), and `createPriorityCollapser.test.ts` pass.
- Browser (Cursor Cloud stack): opened the seeded channel in `/app/channels/<id>` and `/app/inbox/channel/<id>`; at ~1600px the tabs show text labels, at 800px they collapse to icons, icon tabs switch content, tooltips show the tab name, and widening restores the labels. The pill track is fully visible (not clipped) in both states.

Wide:

[Wide channel top bar, tab strip fully visible](https://cursor.com/agents/bc-88d7663a-fb3f-49eb-b35b-8140a5de7383/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fchannel_tabs_not_clipped_wide_zoom.png)

Narrow (800px window):

[Narrow channel top bar with icon tabs, fully visible](https://cursor.com/agents/bc-88d7663a-fb3f-49eb-b35b-8140a5de7383/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fchannel_tabs_not_clipped_narrow_zoom.png)

[Channel top bar at a narrow width with icon tabs](https://cursor.com/agents/bc-88d7663a-fb3f-49eb-b35b-8140a5de7383/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fchannel_tabs_not_clipped_narrow.png)

Home inline detail, narrow:

[Home inline channel detail at a narrow width with icon tabs](https://cursor.com/agents/bc-88d7663a-fb3f-49eb-b35b-8140a5de7383/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fhome_channel_tabs_narrow_icons.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-88d7663a-fb3f-49eb-b35b-8140a5de7383?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-88d7663a-fb3f-49eb-b35b-8140a5de7383&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
