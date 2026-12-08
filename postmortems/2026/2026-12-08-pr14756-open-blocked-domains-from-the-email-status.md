---
pr: 14756
title: "fix(crm): open blocked domains from the email status"
date: 2026-12-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/settings/components/settings-search-target.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
  - "apps/web/src/lib/core/signal/settingsTab.ts"
  - "apps/web/src/features/settings/context/mobile-settings.tsx"
  - "apps/web/src/features/settings/Settings.tsx"
  - "apps/web/tests/email-e2e/full-stack-crm.spec.ts"
  - "apps/web/tests/functional/settings-search-target.spec.ts"
  - "apps/web/tests/functional/settings-search-target/fixture.tsx"
  - "apps/web/tests/functional/settings-search-target/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "apps/docs/product/crm.mdx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): open blocked domains from the email status

[#14756](https://github.com/macro-inc/macro/pull/14756).

## Symptom

A company's Email blocked link opened CRM settings with the domain controls below the viewport and keyboard focus on the panel.

## Root cause

The record action supplied only the CRM tab. It did not pass the section target used by Settings search, and generic panel focus could override a more specific destination. In addition, `SettingsSearchTarget` scrolled once and disconnected its observer immediately; on desktop CRM settings, the lazy `MemberAccess` Suspense skeleton above Blocked domains collapsed to `0px` milliseconds later under `[overflow-anchor:none]`, shifting the focused add field above the viewport.

## Fix

Pass a blocked-domains input target through the existing Settings search reveal component, clear it on ordinary navigation, and prevent pending panel-focus callbacks from overriding it. In `SettingsSearchTarget`, scroll to show the section while ensuring the focused control stays in view, and keep tracking layout mutations and resizes through the reveal window until the user scrolls or navigates.

## How it was found

A deployed desktop and phone walkthrough checked the record action's destination and keyboard focus, and the full-stack desktop CRM cases caught the post-focus layout shift when `toBeInViewport` failed with ratio 0.

## Prevention

Added CI-wired Chromium Playwright tests in `apps/web/tests/functional/settings-search-target.spec.ts` reproducing the collapsing skeleton (`viewport ratio 0` failure before the fix) and growing-content layout shifts, user-scroll cancellation, and `settingsTarget` cleanup/search superseding, and extended the existing desktop and phone CRM browser cases to require the domain add field to be focused and in the viewport after activating the record status.

## Prior art

- [#7484](https://github.com/macro-inc/macro/pull/7484): reuse the shared reveal component for lazy settings pages.
- [#14434](https://github.com/macro-inc/macro/pull/14434): stable section targets identify rendered settings controls.
- [#12550](https://github.com/macro-inc/macro/pull/12550): carry navigation targets across phone adapters and reused panes.
