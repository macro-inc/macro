---
pr: 10917
title: "fix(channels): show all favorites in mobile sections"
date: 2026-11-16
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/ChannelPins.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): show all favorites in mobile sections

[#10917](https://github.com/macro-inc/macro/pull/10917), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The sectioned mobile Chat view inherited the legacy grid's six-favorite limit. Later favorites were omitted even though the redesigned row supports horizontal scrolling.

## Fix

- Show every loaded channel favorite in the sectioned mobile row, in saved order.
- Apply the six-pin limit only to the legacy three-column grid.
- Cover both layouts and favorites whose channel metadata arrives later.
- Update the web and app-agent guides to describe the uncapped scrolling row.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/channels-view.test.tsx`

## Prior art

_not recorded_
