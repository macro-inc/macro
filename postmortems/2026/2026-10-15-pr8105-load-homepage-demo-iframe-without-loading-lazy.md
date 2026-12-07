---
pr: 8105
title: "fix(marketing): load homepage demo iframe without loading=\"lazy\""
date: 2026-10-15
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/HomepageOpenSource.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): load homepage demo iframe without loading="lazy"

[#8105](https://github.com/macro-inc/macro/pull/8105), merged 2026-10-15.

## Symptom

Safari could show the homepage's interactive demo as raw, unstyled HTML.

## Root cause

WebKit ignored the router's `history.replaceState` in a lazy iframe, so the router read a null state and failed before mounting.

## Fix

`HomepageOpenSource.tsx` replaces native lazy loading with an `IntersectionObserver` that assigns the frame URL when the demo comes near the viewport. The load handler ignores the initial blank frame.

## How it was found

A minimal Playwright WebKit reproduction showed that `history.state` stayed null in a lazy iframe.

## Prevention

No new regression test added.

## Prior art

None found.
