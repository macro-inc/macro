---
pr: 14770
title: "fix(settings): close narrow navigation overlay on selection"
date: 2026-12-08
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/components/settings-sidebar.tsx"
  - "apps/web/tests/email-e2e/full-stack-crm.spec.ts"
  - "apps/web/tests/functional/settings-navigation.spec.ts"
  - "apps/web/tests/functional/settings-navigation/fixture.tsx"
  - "apps/web/tests/functional/settings-navigation/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "apps/web/tests/ui/i18n/menus.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: written
---

# fix(settings): close narrow navigation overlay on selection

[#14770](https://github.com/macro-inc/macro/pull/14770).

## Symptom

On narrow viewports (below 720px), opening Settings navigation and picking a search result or section scrolled and switched the page behind the menu, but left the navigation overlay and dimmed backdrop covering the page.

## Root cause

`ViewSidebar.Item` only auto-collapses a `ViewShell` sheet (`shell?.aside.isSheet()`), not a narrow non-sheet overlay (`shell.aside.isOverlay()`), and `SettingsSearchResults` renders plain buttons. `SettingsSidebar` forwarded `onSelectResult` and `onSelect` without collapsing the active overlay.

## Fix

In `apps/web/src/features/settings/components/settings-sidebar.tsx`, collapse `ViewShell`'s aside when `shell.aside.isOverlay()` is true after selecting a search result or section item. Section items collapse on click release (preventing click-through under reduced motion), and focus returns to `[data-settings-panel]` if closing the overlay drops focus to `document.body`. Docked wide navigation stays open.

## How it was found

Phone-width full-stack CRM excluded-domain cases in `apps/web/tests/email-e2e/full-stack-crm.spec.ts` failed when the Settings navigation backdrop remained over the selected section.

## Prevention

Added CI-wired Chromium Playwright tests in `apps/web/tests/functional/settings-navigation.spec.ts` covering narrow search selection, pointer (normal and reduced motion) and keyboard section selection, focus retention, and wide docked behavior, wrapped `apps/web/tests/ui/i18n/menus.tsx` in the real `ViewShell.Root` composition, and added a backdrop-gone assertion in `apps/web/tests/email-e2e/full-stack-crm.spec.ts`.

## Prior art

- [#9198](https://github.com/macro-inc/macro/pull/9198) `postmortems/2026/2026-10-30-pr9198-keep-the-narrow-chat-sidebar-open-when-switching.md`: narrow `ViewShell` overlays have independent lifecycle rules from docked sidebars and sheets.
- [#6612](https://github.com/macro-inc/macro/pull/6612) `postmortems/2026/2026-09-18-pr6612-dismissing-narrow-sidebar-is-not-recorded-as.md`: collapsing a narrow overlay updates only the narrow overlay state without overwriting the wide desktop collapse preference.
