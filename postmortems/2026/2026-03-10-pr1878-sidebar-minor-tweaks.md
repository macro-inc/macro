---
pr: 1878
title: "fix[sidebar]: minor tweaks"
date: 2026-03-10
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# fix[sidebar]: minor tweaks

[#1878](https://github.com/macro-inc/macro/pull/1878), merged 2026-03-10.

## Symptom

The sidebar displayed an empty Unread section and a Shortcuts button that was meant to be hidden.

## Root cause

`ChannelsUnreadWidget` always rendered its section and used an empty-list fallback. `AppSidebar` rendered the shortcuts control.

## Fix

Render the Unread section only when `channelGroups().length` is positive. Hide the Shortcuts button in `sidebar.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1850](https://github.com/macro-inc/macro/pull/1850): Moved the shortcuts control within the sidebar.
