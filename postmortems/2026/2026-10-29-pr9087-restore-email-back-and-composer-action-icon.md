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
source: backfilled
---

# fix(web): restore email Back and composer action icon styling

[#9087](https://github.com/macro-inc/macro/pull/9087), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

The shared button redesign (#8859) changed two defaults: a Button without a
`variant` now renders `primary` instead of `ghost`, and Button no longer sizes
descendant SVGs. Two controls that weren't migrated regressed:

- The email thread header's Back button became a filled accent circle with an
  oversized arrow.
- The thread reply composer's Delete reply trash icon (and the attach and
  format icons that use the same composer action button) filled the whole
  32px button, because these icons are `width="100%"`.

Task: MACRO-4291

## Fix

- `email-view/components/EmailDetailView.tsx`: Back is `variant="ghost"` with a
  16px glyph, matching the other header actions, and gets back its "Back"
  tooltip, which the removed `label` prop used to provide.
- `channel/Input/InputActions.tsx`, `comments/discussion/DiscussionInput.tsx`:
  composer action glyphs are sized on the icon like the Add glyph beside them,
  20px on desktop and 24px on touch.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
