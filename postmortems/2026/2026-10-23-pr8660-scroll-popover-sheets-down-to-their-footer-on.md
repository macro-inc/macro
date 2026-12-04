---
pr: 8660
title: "fix(mobile): scroll popover sheets down to their footer on phones"
date: 2026-10-23
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(mobile): scroll popover sheets down to their footer on phones

[#8660](https://github.com/macro-inc/macro/pull/8660), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On a phone, editing a recurring event whose rule opens the custom repeat builder (for example a weekly rule with an end count) made the composer taller than its bottom sheet. The footer with This event / All events, Cancel and Save ended up below the sheet, and nothing scrolled to it, so the edit could not be saved or cancelled from the sheet. At 390x844 the form was 842px tall inside a 736px wrapper whose scrolling parent never scrolled.

## Fix

On touch devices a popover split renders as `MobileDrawer > ScrollBody > Panel.Body > composer`. `Panel.Body` is `min-h-0 overflow-clip`, and as a direct flex child of the scroll body it shrank to the sheet's height and clipped the overflow, so the scroll body never had anything to scroll:

```
before                                   after
ScrollBody (overflow-y-auto, 752px)      ScrollBody (overflow-y-auto, 752px)
└ Panel.Body (min-h-0, clip) 736px       └ div.shrink-0 (natural height)
  └ form 774px → footer clipped            └ Panel.Body 806px
                                             └ form 774px → ScrollBody scrolls
```

The fix gives the body its natural height inside the scroll body, which is exactly what the `@ui` Dialog drawer already does for the same reason (`Dialog.tsx`, "Give desktop surfaces their natural height so their size-full and overflow-clip styles cannot clip the drawer's scroll body"). That is the precedent followed: every other phone sheet built on Dialog, including Add guests, scrolls its whole content in the drawer's scroll body with the actions at the end.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
