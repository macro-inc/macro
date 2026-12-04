---
pr: 1896
title: "fix(icon): Update create icon, email icon, and search icon"
date: 2026-03-17
area: "icon"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/core/internal/IconGallery.tsx"
  - "js/app/packages/macro-icons/wide/animating/email.tsx"
  - "js/app/packages/macro-icons/wide/animating/plus.tsx"
  - "js/app/packages/macro-icons/wide/animating/search.tsx"
  - "js/app/packages/macro-icons/wide/plus.svg"
severity: user-facing
source: enriched
---

# fix(icon): Update create icon, email icon, and search icon

[#1896](https://github.com/macro-inc/macro/pull/1896), merged 2026-03-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`sidebar.tsx` renders `AnimatedPlusIcon` and passes hover state to the create control. The icon changes also update the search alignment and email hover reversal, and `channels-unread-widget.tsx` uses `ChannelIcon`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1875](https://github.com/macro-inc/macro/pull/1875): Updated animated icons used by the same sidebar surfaces.
- [#1816](https://github.com/macro-inc/macro/pull/1816): Changed placement of the sidebar create and search controls.
