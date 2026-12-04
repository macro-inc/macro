---
pr: 3456
title: "fix: disable hover cards on mobile for mentions and user info"
date: 2026-05-21
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/HoverCard.tsx"
  - "js/app/packages/core/component/UserIcon.tsx"
severity: user-facing
source: backfilled
---

# fix: disable hover cards on mobile for mentions and user info

[#3456](https://github.com/macro-inc/macro/pull/3456), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hover-driven previews are not reachable on touch devices and end up stranded on screen. Disable the document mention, user mention, and user info hover cards when isMobile() is true, matching the existing pattern used in ItemPreview.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
