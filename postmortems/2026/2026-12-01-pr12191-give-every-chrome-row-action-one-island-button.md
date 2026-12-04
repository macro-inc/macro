---
pr: 12191
title: "fix(mobile): give every chrome row action one island Button"
date: 2026-12-01
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - ".agents/rules/web/mobile.md"
  - ".agents/rules/web/ui-primitives.md"
  - "apps/web/src/components/ui/components/Button.docs.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/ui/components/ButtonGroup.tsx"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/MobileFilterDrawer.tsx"
  - "apps/web/src/components/view-shell/ViewNavigationControls.tsx"
  - "apps/web/src/features/agents-view/views/mobile/phone-list-header.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-clear-drawer.tsx"
  - "rules/ast-grep-tests/__snapshots__/tsx-button-island-finish-snapshot.yml"
  - "rules/ast-grep-tests/tsx-button-island-finish-test.yml"
  - "rules/ast-grep/tsx-button-island-finish.yml"
severity: user-facing
source: backfilled
---

# fix(mobile): give every chrome row action one island Button

[#12191](https://github.com/macro-inc/macro/pull/12191), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Each action in a mobile chrome row (the floating row of tabs and actions above a touch list) restyled its own `Button` with `island`, a fill and a size on `class`, so the row drifted:

- Mail's and Agents' search buttons were tab pills (`PillButton iconOnly`) with a smaller, dimmer 20px glyph next to the 24px glyphs of the sidebar toggle and filter button.
- The `Button`s shrank below the row's 40px tab pills when Dynamic Type made `rem` smaller (33px against 40px in WebKit at a 13px root), because the button sizes' `min-h-0` and `touch:min-h-9` override the island's 40px minimum.

Follow-up to #12024.

## Fix

- `Button` takes `finish="island"`: the chrome island's fill and hairline edge, 40px high and never smaller, square for `icon-*` sizes and padded for a labelled one (the filter count). `ButtonGroup` doesn't accept it.
- The sidebar toggle (`ViewSidebar.Toggle presentation="pill"`), the filter trigger (`MobileFilterDrawer`, not inline), the notifications clear trigger, the list header's touch search button, and Mail's and Agents' phone search buttons use it, all with 24px glyphs. So do the touch Calendar header's Today and Search actions, which sat in rem-sized header islands; the narrow desktop header's icon-only Today keeps its plain ghost button. The search buttons cancel `pointerdown` (as the pill did) and `mousedown` (iOS still fires it after a cancelled `pointerdown`), so focus stays put until the field takes it.
- New ast-grep rule `tsx-button-island-finish` (CI error) refuses the `island` class on a `Button`. FE-75 in the design-system rule, plus the ui-primitives and mobile rules, make `variant="ghost" finish="island"` the way to build a chrome row action; the Button docs page shows it.
- Tab pills in the row stay `PillTabs` pills: tabs are navigation, islands are actions.

At phone size in Chromium and WebKit, dark and light, the toggle, filter and clear buttons render as before at a 16px root, and now stay 40px like the pills at a smaller one.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `rules/ast-grep-tests/tsx-button-island-finish-test.yml`

## Prior art

_not recorded_
