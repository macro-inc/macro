---
pr: 6594
title: "fix: empty favorites sections"
date: 2026-09-18
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailSection.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/drive-view/views/drive-layout.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
severity: user-facing
source: enriched
---

# fix: empty favorites sections

[#6594](https://github.com/macro-inc/macro/pull/6594), merged 2026-09-18.

## Symptom

Drive and Tasks displayed empty Favorites sections. In the channel rail, an existing favorites list could shrink until only its header was visible.

## Root cause

Drive and Tasks rendered the section unconditionally, while two half-height channel groups could consume the full rail height.

## Fix

Gate the Drive and Tasks sections on having favorites. Give rail favorites content sizing in `ChannelsRailSection.tsx` and place the channel groups in a separate column that uses the remaining height.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
