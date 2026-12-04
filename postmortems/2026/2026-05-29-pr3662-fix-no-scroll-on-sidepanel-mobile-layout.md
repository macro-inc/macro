---
pr: 3662
title: "fix(sidepanel): fix no scroll on sidepanel mobile layout"
date: 2026-05-29
area: "sidepanel"
crates: []
paths:
  - "js/app/packages/app/component/side-panel/SidePanel.tsx"
severity: user-facing
source: enriched
---

# fix(sidepanel): fix no scroll on sidepanel mobile layout

[#3662](https://github.com/macro-inc/macro/pull/3662), merged 2026-05-29.

## Symptom

The side panel content could not scroll in the mobile layout.

## Root cause

The mobile branch of `SidePanelLayoutInner` rendered `SidePanelOutlet` inside a plain div with no scroll wrapper.

## Fix

Wrap the mobile outlet in `Scroll` in `side-panel/SidePanel.tsx`. Keep the inner width constraints inside the scrollable area.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
