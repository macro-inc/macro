---
pr: 7090
title: "fix(web): keep the mobile compose send button filled in the header island"
date: 2026-09-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/index.css"
severity: user-facing
source: enriched
---

# fix(web): keep the mobile compose send button filled in the header island

[#7090](https://github.com/macro-inc/macro/pull/7090), merged 2026-09-28.

## Symptom

The standalone mobile email composer's Send arrow was barely visible against its header
island.

## Root cause

The `header-actions` selector overrode the Send button's fill inside the right-side
header slot, including buttons inside a `HeaderIsland`.

## Fix

`apps/web/src/index.css` excludes descendants of `data-header-island` from the header
button reset. The mobile Send button keeps its filled circle.

## How it was found

iPhone emulation in Chrome showed a transparent background on the enabled composer
button before the fix.

## Prevention

No new regression test added.

## Prior art

- [#6944](https://github.com/macro-inc/macro/pull/6944): Introduces the header button styling reset.
