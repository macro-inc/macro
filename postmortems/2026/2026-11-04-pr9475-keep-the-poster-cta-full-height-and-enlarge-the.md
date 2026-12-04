---
pr: 9475
title: "fix(marketing-video): keep the poster CTA full height and enlarge the hero"
date: 2026-11-04
area: "marketing-video"
crates: []
paths:
  - "tooling/marketing-video/posters.html"
severity: internal
source: enriched
---

# fix(marketing-video): keep the poster CTA full height and enlarge the hero

[#9475](https://github.com/macro-inc/macro/pull/9475), merged 2026-11-04.

## Symptom

Poster variants with a hero image rendered a thinner call-to-action button than the news cards.

## Root cause

`posters.html` let the oversized hero and the call-to-action shrink together in the flex frame.

## Fix

Make the hero the flexible element and keep the call-to-action at 84 pixels. Tighten format-specific gaps to make more room for the hero.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
