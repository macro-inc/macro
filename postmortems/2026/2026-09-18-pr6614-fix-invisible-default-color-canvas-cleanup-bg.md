---
pr: 6614
title: "fix(colors): fix invisible default color canvas, cleanup bg-message"
date: 2026-09-18
area: "colors"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/email-message/components/message-card.test.tsx"
  - "apps/web/src/features/email-message/components/message-card.tsx"
  - "apps/web/src/features/entity/extractors-search/search-content-hit-row.tsx"
  - "apps/web/src/lib/core/component/AI/component/debug/StaticMarkdownStream.tsx"
  - "apps/web/src/lib/core/internal/DataDebug.tsx"
  - "apps/web/src/lib/core/util/oklchToRgb.test.ts"
  - "apps/web/src/lib/core/util/oklchToRgb.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(colors): fix invisible default color canvas, cleanup bg-message

[#6614](https://github.com/macro-inc/macro/pull/6614), merged 2026-09-18.

## Symptom

A neutral default color could be invisible on the canvas.

## Root cause

`oklchToRgb.ts` did not interpret the OKLCH `none` hue in neutral colors.

## Fix

The color converter maps the missing hue to zero. The patch also replaces the old message background token in call, email, search, and debug surfaces.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/oklchToRgb.test.ts` checks neutral colors and numeric hue conversion. `apps/web/src/features/email-message/components/message-card.test.tsx` updates coverage for the message surface.

## Prior art

None found.
