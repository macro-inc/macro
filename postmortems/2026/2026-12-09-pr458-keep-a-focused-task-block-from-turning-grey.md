---
pr: 458
title: "fix(calendar): keep a focused task block from turning grey"
date: 2026-12-09
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/calendar/calendar.css"
severity: user-facing
source: written
---

# fix(calendar): keep a focused task block from turning grey

[#458](https://github.com/macro-inc/macro-internal/pull/458).

## Symptom

After a planned task block's editor was closed with Escape, the block was
painted solid grey with a dark ring and stayed that way until focus moved
elsewhere, most visibly in the light theme.

## Root cause

Task blocks and timed due pins are created with `interactive: true`, so they
take keyboard focus, and closing the editor returns focus to the block.
FullCalendar's stock rule `.fc-event:focus::after` fills a focused event with
`--fc-event-selected-overlay-color` (`rgba(0,0,0,.25)`). The calendar's styles
never cleared that variable because event blocks were not focusable before.

## Fix

`calendar.css` sets `--fc-event-selected-overlay-color: transparent` on task
blocks and due chips. The calendar's own focus ring (`--calendar-event-ring`)
still marks the focused block.

## How it was found

A post-deploy walk on the dev environment: the block's own computed background
was unchanged while it looked grey, which pointed at the pseudo-element.

## Prevention

None added. The overlay is a third-party stylesheet rule on a pseudo-element,
which the unit tests do not render; the walk for calendar block changes now
includes closing the editor with Escape in both themes.

## Prior art

None found.
