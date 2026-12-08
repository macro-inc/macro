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

The record action supplied only the CRM tab. It did not pass the section target used by Settings search, and generic panel focus could override a more specific destination.

## Fix

Pass a blocked-domains input target through the existing Settings search reveal component. Clear it on ordinary navigation and prevent pending panel-focus callbacks from overriding it.

## How it was found

A deployed desktop and phone walkthrough checked the record action's destination and keyboard focus.

## Prevention

The existing desktop and phone CRM browser cases now require the domain add field to be focused and in the viewport after activating the record status. A targeted real-browser check fails with the previous reveal component and passes with the new one at both widths.

## Prior art

- [#7484](https://github.com/macro-inc/macro/pull/7484): reuse the shared reveal component for lazy settings pages.
- [#14434](https://github.com/macro-inc/macro/pull/14434): stable section targets identify rendered settings controls.
- [#12550](https://github.com/macro-inc/macro/pull/12550): carry navigation targets across phone adapters and reused panes.
