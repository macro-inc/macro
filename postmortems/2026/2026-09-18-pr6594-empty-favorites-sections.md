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
source: backfilled
---

# fix: empty favorites sections

[#6594](https://github.com/macro-inc/macro/pull/6594), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two related sidebar favorites problems.

**Drive and Tasks sidebars** rendered a "Favorites" header with a "No favorites yet" placeholder when the user had no favorites. They now hide the section entirely, matching the main app sidebar.

- `TasksSidebar`: wrap the favorites `CollapsibleSection` in a `Show` on the filtered favorites count and drop the placeholder row.
- `DriveLayout`: add a `hasFavorites` prop and only render the favorites `CollapsibleSection` when it is true. `DriveViewContent` passes the filtered favorites count and drops the placeholder row.

**Chat rail** showed a Favorites header with nothing under it even though channel favorites existed. Both channel groups cap at half the sidebar height, so once each list was long enough to hit that cap the flex algorithm froze them there and shrank the favorites section above them to zero. Only its header, which cannot shrink, stayed visible.

- `CollapsibleSectionRoot` in the rail takes a `sizing` prop (`half`, `fill`, or `content`) in place of the `fillAvailable` boolean. Favorites uses `content`: natural height, never shrunk, capped at a third of the sidebar.
- The two groups now live in their own flex column, so their half-height caps resolve against the space left after favorites rather than the whole sidebar.

Linear: MACRO-3490

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
