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
source: backfilled
---

# fix(home): preserve conversation avatars in detail breadcrumbs

[#8930](https://github.com/macro-inc/macro/pull/8930), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Home opened direct messages correctly but replaced their avatars with a generic channel icon in the detail breadcrumb. Shared detail breadcrumbs had the same identity loss.

## Fix

- Reuse the conversation identity renderer for Home, shared breadcrumbs, and channel titles.
- Preserve participant and agent avatars, channel pictures, and channel glyphs without changing routes or editors.
- Resolve message and thread breadcrumbs through their parent channel, and keep avatar clicks within breadcrumb navigation.
- Document the behavior and include browser proof.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx`
- `apps/web/src/features/channel/Channel/tests/channel-detail-top-bar.test.tsx`

## Prior art

_not recorded_
