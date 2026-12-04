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
source: enriched
---

# fix(mobile): give every chrome row action one island Button

[#12191](https://github.com/macro-inc/macro/pull/12191), merged 2026-12-01.

## Symptom

Mobile chrome actions could be smaller or visually weaker than adjacent tab pills, especially at a smaller root font size.

## Root cause

Individual controls recreated the island styles, while rem-based button minimums could override their intended pixel height.

## Fix

Add `Button`'s `finish="island"` with a 40-pixel minimum and use it for touch chrome actions. Keep tabs on `PillTabs` and use consistent 24-pixel glyphs for the actions.

## How it was found

_not recorded_

## Prevention

Add the `tsx-button-island-finish` rule and fixture in `rules/ast-grep-tests/tsx-button-island-finish-test.yml`.

## Prior art

- [#12024](https://github.com/macro-inc/macro/pull/12024): Earlier mobile chrome sizing work.
