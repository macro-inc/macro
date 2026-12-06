---
pr: 12006
title: "fix(desktop): keep Calendar's header Search on screen in a narrow window"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.test.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(desktop): keep Calendar's header Search on screen in a narrow window

[#12006](https://github.com/macro-inc/macro/pull/12006), merged 2026-11-24.

## Symptom

Calendar's Search events button could be cut off in a narrow desktop split.

## Root cause

The header renamed the shared container used to collapse New, and the period controls could grow past the pane without wrapping.

## Fix

`Header.tsx` retains the shared container and collapses Today to an icon. When space gets tighter, Search wraps onto a second row.

## How it was found

A native smoke run reproduced clipped header controls at 440 px.

## Prevention

The native smoke runner in `apps/web/tests/native/runner.ts` checks narrow calendar header visibility.

## Prior art

None found.
