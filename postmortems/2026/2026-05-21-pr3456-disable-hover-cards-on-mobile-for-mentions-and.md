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
source: enriched
---

# fix: disable hover cards on mobile for mentions and user info

[#3456](https://github.com/macro-inc/macro/pull/3456), merged 2026-05-21.

## Symptom

Mention and user-info hover cards could get stranded on screen on touch devices.

## Root cause

The shared `HoverCard` only passed through the caller's disabled prop, allowing hover-driven behavior on touch devices.

## Fix

Combine `props.disabled` with `isTouchDevice()` in `HoverCard.tsx`. Apply the guard centrally to consumers of the shared card.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1282](https://github.com/macro-inc/macro/pull/1282): Earlier change to use the shared hover card for item previews.
