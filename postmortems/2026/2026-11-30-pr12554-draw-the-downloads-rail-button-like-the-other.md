---
pr: 12554
title: "fix(sidebar): draw the Downloads rail button like the other rail items"
date: 2026-11-30
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/footer-actions.test.tsx"
  - "apps/web/src/components/app/sidebar-next/footer-actions.tsx"
  - "apps/web/src/components/app/sidebar-next/nav-glyph.tsx"
severity: user-facing
source: backfilled
---

# fix(sidebar): draw the Downloads rail button like the other rail items

[#12554](https://github.com/macro-inc/macro/pull/12554), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

The rail's Downloads button drew its glyph in a round accent-coloured badge, so it stood out from every other rail item. Task: https://macro.com/app/task/01a22e60-bb8c-719f-93fb-3d1ee6ce27d1

## Fix

- `sidebar-next/footer-actions.tsx`: `DownloadsButton` draws its glyph through `NavGlyph` at 24px, the size of Help and the Settings gear beside it, with no accent background. It now takes the ghost button's ink at rest and on hover, and `bg-hover text-ink` when active, like Settings. Its behaviour (Shift opens a split), tooltip, active state and visibility rules are unchanged. The doc comment no longer says it is drawn like the update button, which keeps its own look.
- `sidebar-next/nav-glyph.tsx`: a single-icon `NavGlyph` marks its glyph `aria-hidden`, as the two-icon swap already did, so Downloads keeps the `aria-hidden` its old glyph had.
- `footer-actions.test.tsx`: covers the button's active and inactive state on the Settings pages.

Checked in headless Chromium, light and dark, at rest, on hover and when active: Downloads' glyph size, colour and background match Help's (and Settings' when active).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/sidebar-next/footer-actions.test.tsx`

## Prior art

_not recorded_
