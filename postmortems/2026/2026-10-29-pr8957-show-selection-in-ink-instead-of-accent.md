---
pr: 8957
title: "fix(mobile): show selection in ink instead of accent"
date: 2026-10-29
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileDockButton.tsx"
  - "apps/web/src/components/app/mobile/MobileDockRow.tsx"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/PillTabs.tsx"
  - "apps/web/src/components/view-shell/MobileFilterDrawer.tsx"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(mobile): show selection in ink instead of accent

[#8957](https://github.com/macro-inc/macro/pull/8957), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

The phone dock and the pill tab strips marked the current destination with the
workspace accent, so the selected icon and tab read as blue links rather than as
"you are here". Jacob and Teo asked for the active dock icon and the active top
tab to be white in dark mode and black in light mode; Peter scoped it to using
`ink` for selection wherever the mobile chrome used `accent`.

## Fix

Ink on its own cannot carry selection in the dock, because the dock island
already sets `text-ink` on every button. Selection now works the way an iOS tab
bar does: the selected control keeps full ink and its siblings dim.

```
dock island      [ bell  calendar  mail  chat  agents | ^ More ]
  before          accent   ink      ink   ink    ink     ink
  after           ink      muted    muted muted  muted   muted
  after (on an overflow view such as Tasks)
                  muted    muted    muted muted  muted   ink
```

`accent` stays where it means attention rather than selection: unread dots and
filter count badges are unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
