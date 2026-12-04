---
pr: 9471
title: "fix(website): keep the sample workspace hidden until its entrance plays"
date: 2026-11-03
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/HomepageOpenSource.tsx"
  - "apps/marketing/src/features/marketing/components/animateDemoEntrance.ts"
  - "apps/marketing/src/features/marketing/components/homepage-open-source.css"
severity: user-facing
source: enriched
---

# fix(website): keep the sample workspace hidden until its entrance plays

[#9471](https://github.com/macro-inc/macro/pull/9471), merged 2026-11-03.

## Symptom

The homepage workspace appeared early, disappeared when its entrance began, and then faded back in.

## Root cause

`animateDemoEntrance` built keyframes only once the section scrolled into range, leaving nothing to hide the workspace beforehand.

## Fix

Set `data-entrance-waiting` in the prerendered `HomepageOpenSource.tsx` and hide the wallpaper and carousel in CSS while it is set. Clear it when the animation is ready, the visitor engages, or reduced motion applies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8457](https://github.com/macro-inc/macro/pull/8457): It addressed an earlier flash of the homepage demo at startup.
