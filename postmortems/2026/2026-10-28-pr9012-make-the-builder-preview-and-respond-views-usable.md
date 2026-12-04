---
pr: 9012
title: "fix(forms): make the builder, preview and respond views usable on phones"
date: 2026-10-28
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileCreateMenu.tsx"
  - "apps/web/src/features/block-form/components/builder/builder-chrome.test.tsx"
  - "apps/web/src/features/block-form/components/builder/builder-chrome.tsx"
  - "apps/web/src/features/block-form/components/builder/draft-input.test.tsx"
  - "apps/web/src/features/block-form/components/builder/draft-input.tsx"
  - "apps/web/src/features/block-form/form-block.tsx"
  - "apps/web/src/features/block-form/form-respond-page.tsx"
  - "apps/web/src/features/block-form/views/builder-view.tsx"
  - "docs/agent-guide/forms.md"
severity: user-facing
source: backfilled
---

# fix(forms): make the builder, preview and respond views usable on phones

[#9012](https://github.com/macro-inc/macro/pull/9012), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The form builder, preview and respond views were unusable at phone width (MACRO-01a1615b-5a04-7c13-8c91-4f99abfdefa4):

- The Build / Responses / Settings tabs sat in the floating header next to the name and four actions, were crushed to a single letter, and could not be tapped (the header ignores taps outside islands, so the page underneath took them).
- The bottom **Add section / Add gate / Add meeting link** row clipped its labels and overflowed the page sideways, and the page's **New** floated over the builder.
- Long form names clipped (single-line input), and the database pill ran off the screen.
- The respond route (live and Preview) ignored the safe area and the dock, so the title went under the status bar and the last question could not scroll clear of the Submit bar.

## Fix

- `form-block.tsx`: on touch devices the tabs render in the page (`InlineFormHeader`) instead of the floating header; desktop is unchanged.
- `builder-view.tsx`: on touch, the add actions float above the dock through `FloatRegion` (accessory) as an **Add** menu built on the shared `MobileCreateMenu`, replacing New while Build is active and hiding with the keyboard. Desktop keeps the inline row; its buttons now wrap instead of clipping.
- `MobileCreateMenu.tsx`: optional trigger `label` (defaults to New).
- `builder-chrome.tsx` / `draft-input.tsx`: the form name is a `DraftTextarea` in a new `singleLine` mode (trimmed, never empty, Enter commits), so it wraps.
- `Button.tsx`: the tooltip wrapper gets `max-w-full`, so a button's own `max-w-full` truncates its label (this is what pushed the database pill off-screen).
- `form-respond-page.tsx`: the scroller reserves `--safe-top` and `--mobile-content-inset-bottom` on touch.
- `docs/agent-guide/forms.md`: touch tabs and the Add menu.

Decisions:
- Tabs move into the page rather than shrinking the header actions: the header has room for the name and actions, not a three-tab selector as well.
- The add actions reuse the dock's unfolding create menu (the same pattern as New) rather than three pills, which do not fit at 390px.
- The respond view's fixed Back/Next/Submit bar stays as is: anonymous respondents get a shell without the floating-region host, so moving it into `FloatRegion` would hide it there. Only its scroll clearance was fixed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-form/components/builder/builder-chrome.test.tsx`
- `apps/web/src/features/block-form/components/builder/draft-input.test.tsx`

## Prior art

_not recorded_
