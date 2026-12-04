---
pr: 12011
title: "fix(calendar): keep the header Search on its wrapped row, off New"
date: 2026-11-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep the header Search on its wrapped row, off New

[#12011](https://github.com/macro-inc/macro/pull/12011), merged 2026-11-24.

## Symptom

Calendar Search could cover the New button at 360 pixels, and Today could be clipped at 320 pixels.

## Root cause

Search wrapped to a new slot, but its overlay stayed absolutely positioned at the top of the unwrapped controls box. The period controls also could not wrap.

## Fix

`Header.tsx` anchors the narrow Search overlay at the bottom of the controls and lets the period controls wrap. The overlay stays with its row and the upper controls remain reachable.

## How it was found

Native desktop checks reproduced the overlap at 360 pixels and clipping at 320 pixels.

## Prevention

`apps/web/tests/native/runner.ts` adds both widths and checks Search open and closed.

## Prior art

- [#12006](https://github.com/macro-inc/macro/pull/12006): Earlier narrow Calendar Search visibility fix that exposed the wrapped-row case.
