---
pr: 13717
title: "fix(desktop): keep the redesigned Drive header's New and Search on screen in a narrow window"
date: 2026-12-04
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/browser-test/drive-redesign.browser.e2e.ts"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-header.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-sidebar.tsx"
  - "apps/web/src/lib/i18n/locales/en/drive.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13717-keep-the-redesigned-drive-header-s-new-and-search-on-screen.md"
severity: user-facing
source: written
---

# fix(desktop): keep the redesigned Drive header's New and Search on screen in a narrow window

[#13717](https://github.com/macro-inc/macro/pull/13717), merged 2026-12-04.

## Symptom

The nightly Linux native smoke and full suites failed at the Drive narrow-header
check: at a 440px window, Grid, Sort files, New and Search Drive were laid out
past the header's right edge. In a narrow desktop window, a person using the
redesigned Drive could not reach New or Search.

## Root cause

The Drive redesign (`enable-drive-redesign`, on by default wherever Vite runs
with HMR, which includes the native harness) shipped a new header,
`drive-redesign-header.tsx`. It kept List, Grid, Sort and the Browse / All files
tabs at every width. The title has flex-basis auto and the actions row has
flex-basis 0, so the title kept its full width and the actions overflowed. The
narrow-window collapse that #12393 added lived only in the old
`drive-header.tsx`. Once the header fit, a second problem showed: the sidebar's
My folders search button was also named "Search Drive". It comes first in the
DOM, so a lookup by that name found the sidebar button, not the header's search.

## Fix

The redesigned header measures its actions row with `createLabelCollapse` and
hides List/Grid/Sort first, then the Browse / All files tabs, before New or
Search would leave the pane. Hidden controls sit in `display: contents`
wrappers, so the row's children stay the same. The sidebar button is now
named "Search folders", which is what it does.

## How it was found

The nightly native smoke run failed. It was reproduced on main with
`native:e2e:smoke`, and reading the code showed that the redesign header had
no collapse.

## Prevention

The existing native check (`runner.ts`, Drive header 440px to 320px and
restored) now covers the redesign, because the harness runs with it on. A new
desktop header copies the collapse its predecessor had: the redesign replaced
the header component and lost it.

## Prior art

- #12393: the same bug in the old Drive header, fixed with `createLabelCollapse`, and the native check this run tripped.
- #12008, #11878, #12396: Tasks, Email and Companies headers, all fixed the same way.
- #13407: once a measured collapse hides labels, it keeps them hidden in every narrower pane; gaps change only as a measured step.
- #13282: tooltip portals must not count as content changes, or the collapse loops.
