---
pr: 4716
title: "fix(sidebar): follow up - dismiss try options, conversations and workspace sections"
date: 2026-07-10
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/collapsible-sidebar-section.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): follow up - dismiss try options, conversations and workspace sections

[#4716](https://github.com/macro-inc/macro/pull/4716), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`sidebar.tsx` adds per-item visibility for shortcuts and Try suggestions, and labels the channel destination Channels. `ChannelsUnreadWidget` drops its separate open-Channels action and simplifies the unread section.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
