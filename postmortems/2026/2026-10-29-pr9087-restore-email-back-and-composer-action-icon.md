---
pr: 9087
title: "fix(web): restore email Back and composer action icon styling"
date: 2026-10-29
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/InputActions.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/lib/core/comments/discussion/DiscussionInput.tsx"
severity: user-facing
source: enriched
---

# fix(web): restore email Back and composer action icon styling

[#9087](https://github.com/macro-inc/macro/pull/9087), merged 2026-10-29.

## Symptom

The email Back button became a filled accent circle, and reply composer action icons expanded to fill their buttons.

## Root cause

The shared Button redesign changed the default variant to primary and stopped sizing descendant SVGs. These controls still relied on the old defaults.

## Fix

`EmailDetailView.tsx` sets the ghost variant, tooltip, and arrow size explicitly. `InputActions.tsx` and `DiscussionInput.tsx` size their composer glyphs directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8859](https://github.com/macro-inc/macro/pull/8859): Changed the shared Button defaults that exposed these unmigrated controls.
