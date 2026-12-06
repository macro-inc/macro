---
pr: 7195
title: "fix(web): update tab titles for routed details"
date: 2026-09-29
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/entity-detail/EntityDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/block-md/component/MarkdownDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/components/FileDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
severity: user-facing
source: enriched
---

# fix(web): update tab titles for routed details

[#7195](https://github.com/macro-inc/macro/pull/7195), merged 2026-09-29.

## Symptom

A tab's title could stay stale when navigating to routed details.

## Root cause

Title updates were tied to split label components, which routed detail surfaces did not consistently mount.

## Fix

Add `useSplitDisplayName` in the split layout utilities and use it in labels and routed detail hosts. Update and clean up the title through the active split handle.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx`.

## Prior art

None found.
