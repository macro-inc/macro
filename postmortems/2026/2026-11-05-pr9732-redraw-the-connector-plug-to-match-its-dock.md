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
source: backfilled
---

# fix(ui): redraw the connector plug to match its dock neighbors

[#9732](https://github.com/macro-inc/macro/pull/9732), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

The External (connectors) plug in the desktop rail and the mobile views sheet was 11 units wide, narrower and lighter than the bell, calendar, chat and folder glyphs next to it, so it read as a stray mark rather than "connectors".

## Fix

- Redraw `plug`, its active `plug-fill` and the shared `plugs` drawing: two prongs over a 13-unit rounded body with restrained top radii and a short cord, filling the family's 18-unit optical area at the same 2-unit stroke. The active variant keeps the outline's silhouette and center.
- Document the geometry in the icon system README.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
