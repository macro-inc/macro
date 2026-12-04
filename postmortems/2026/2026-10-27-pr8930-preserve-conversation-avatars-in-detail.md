---
pr: 8930
title: "fix(home): preserve conversation avatars in detail breadcrumbs"
date: 2026-10-27
area: "home"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/entity-detail/EntityDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-top-bar.test.tsx"
  - "apps/web/src/features/channel/components/ChannelTopIcon.tsx"
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/images/home-conversation-identity.png"
severity: user-facing
source: enriched
---

# fix(home): preserve conversation avatars in detail breadcrumbs

[#8930](https://github.com/macro-inc/macro/pull/8930), merged 2026-10-27.

## Symptom

Opening a DM from Home replaced its participant avatar with a generic icon in the detail breadcrumb.

## Root cause

The shared breadcrumb mapped channel, message, and thread targets to a generic channel icon.

## Fix

Resolve the parent channel for each target and reuse `ChannelTitleIcon` in the breadcrumb and channel detail. Disable nested avatar actions so breadcrumb clicks still navigate.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx` and `channel-detail-top-bar.test.tsx` for conversation identity.

## Prior art

None found.
