---
pr: 9732
title: "fix(ui): redraw the connector plug to match its dock neighbors"
date: 2026-11-05
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/fill/plug-fill.svg"
  - "apps/web/src/components/icon/system/regular/plug.svg"
  - "apps/web/src/components/icon/system/regular/plugs.svg"
severity: user-facing
source: enriched
---

# fix(ui): redraw the connector plug to match its dock neighbors

[#9732](https://github.com/macro-inc/macro/pull/9732), merged 2026-11-05.

## Symptom

The connector plug glyph looked narrower and lighter than neighboring navigation icons.

## Root cause

The plug drawing occupied 11 units of width in the navigation icon family.

## Fix

Redraw `plug.svg`, `plug-fill.svg`, and `plugs.svg` to share a larger centered silhouette. Document the geometry in the icon system README.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
