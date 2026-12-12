---
pr: 1223
title: "fix(crm): keep focus in Who can see this while Try again reads"
date: 2026-12-12
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/record-privacy-menu.tsx"
severity: user-facing
source: written
---

# fix(crm): keep focus in Who can see this while Try again reads

## Symptom

When the read behind a record's Who can see this menu failed, the menu offered
Couldn’t load. Try again. Pressing it with the keyboard started a new read,
and focus fell to the page until the answer arrived: arrow keys did nothing,
and a screen reader lost its place in the open menu.

## Root cause

Try again is the menu's only row in the failed state. Its read switches the
menu to its loading row, which unmounts the focused row, and the browser drops
focus to the body. On an open that starts loading, Kobalte focuses the menu
content itself, but nothing did that when the menu moved into loading while
already open.

## Fix

`record-privacy-menu.tsx` focuses the menu content, without scrolling, when
the menu is open, enters its loading row, and focus is outside the menu. The
existing first-choice highlight still runs once the answer arrives, so focus
then lands on Team.

## How it was found

The dev walk of the Who can see this fixes (MACRO-9550), with the menu's read
stubbed to fail in one page and a per-frame focus recorder.

## Prevention

A crm-record-privacy functional test presses Try again by keyboard on a held
read. It expects the menu focused during the read, then Team, then Just me on
ArrowDown. It fails on the old code with focus on the body.

## Prior art

- #597 kept CRM Retry controls focusable while their retry runs: a control
  that unmounts or disables itself mid-action drops focus to the page.
- #877 held focus on a labelled container while a step ran: when the focused
  element must go, hand focus to its container, not to nothing.
- #932 kept focus on this menu's trigger while a change saves: same control,
  same rule for the trigger.
- #1169 highlights the first choice when the menu leaves loading; this change
  covers the move into loading, and leaves that highlight to finish the job.
