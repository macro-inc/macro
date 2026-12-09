---
pr: 466
title: "fix(calendar): keep today recognizable in narrow toolbars"
date: 2026-12-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/tests/email-e2e/full-stack-calendar.spec.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): keep today recognizable in narrow toolbars

[#466](https://github.com/macro-inc/macro-internal/pull/466).

## Symptom

At narrow calendar widths, Today appeared as an unexplained date number.

## Root cause

The final measured header collapse step selected a date-only button. Only the
phone presentation wrapped that date in the existing calendar glyph, so the
compact desktop presentation lost its visual connection to calendar navigation.

## Fix

Use the existing calendar-and-date glyph in both compact presentations. Keep
the desktop button size, collapse order, tooltip, and shortcut unchanged, and
name the action Today for assistive technology.

## How it was found

A narrow-layout report led to inspecting the measured collapse sequence and
the desktop and phone branches of the shared Today button.

## Prevention

The existing full-stack calendar spec now covers compact desktop recognition,
control bounds and overlap at narrow widths, restoring the full label, and the
phone calendar-and-date action. Browser execution is a separate verification step.

## Prior art

- [#13407](https://github.com/macro-inc/macro/pull/13407),
  `postmortems/2026/2026-12-03-pr13407-keep-header-labels-collapsed-in-every-narrower.md`:
  keep spacing changes inside the measured collapse sequence.
- [#13091](https://github.com/macro-inc/macro/pull/13091),
  `postmortems/2026/2026-12-03-pr13091-keep-the-header-steady-while-paging-and-loading.md`:
  preserve matching loaded and skeleton control sizes to avoid layout shifts.
