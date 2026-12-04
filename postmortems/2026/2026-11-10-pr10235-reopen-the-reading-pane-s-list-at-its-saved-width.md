---
pr: 10235
title: "fix(email): reopen the reading pane's list at its saved width"
date: 2026-11-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.detail.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/view-shell-layout.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/use-reading-pane-list-width.test.ts"
  - "apps/web/src/features/email-view/use-reading-pane-list-width.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): reopen the reading pane's list at its saved width

[#10235](https://github.com/macro-inc/macro/pull/10235), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Dragging the divider between the email list and the reading pane did not
stick: after a reload the list came back at a different width
([task](https://macro.com/app/task/01a1c6c3-fe82-748f-a4d0-4ac4d2a987d2)).

The width was being saved on every drag. It was not applied on load.
`ViewShell.Main` gave the saved width to the resize solver only as the list
panel's initial share. The reading pane then joined the layout with an equal
third, which scaled the list's share down, and the solver spread the leftover
between the two by headroom. With a 256px sidebar:

| Split width | Saved list width | List width after reload |
| --- | --- | --- |
| 1600 | 440 (default) | 386 |
| 1600 | 600 | 435 |
| 1600 | 720 | 501 |
| 2400 | 600 | 486 |

The list also grew and shrank with the window, so even without a reload it
drifted away from the width a reload would restore. A saved value that was not
a number reached the layout as `NaN`.

## Fix

`ViewShell.Main` now holds its configured width beside an inline detail on
every automatic layout (first layout, window or split resize, sidebar toggle),
the way sidebars already hold theirs. The detail takes what is left.

```
before   | sidebar 256 | list: share-based, drifts | reader: share-based |
after    | sidebar 256 | list: saved width, held   | reader: the rest    |
```

Drags are unchanged: they move the divider freely and report the new width,
which Email saves and feeds back as the width to hold.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.detail.test.tsx`
- `apps/web/src/features/email-view/use-reading-pane-list-width.test.ts`

## Prior art

_not recorded_
