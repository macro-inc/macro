---
pr: 6958
title: "fix(web): refine split colors and dialog spacing"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.tsx"
  - "apps/web/src/components/app/sidebar-next/sidebar-rail.tsx"
  - "apps/web/src/components/ui/components/CommandMenuPrimitives.tsx"
  - "apps/web/src/features/calendar/components/composer/EventDateTimeInputs.tsx"
  - "apps/web/src/features/calendar/components/composer/EventDateTimeRangeFields.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/channel/CreateChannelModal.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/companies/CreateCompanyModal.tsx"
  - "apps/web/src/features/companies/CreateContactModal.tsx"
  - "apps/web/src/features/property/component/modal/CreatePropertyModal.tsx"
  - "apps/web/src/features/property/tags/TagEditorDialog.tsx"
  - "apps/web/src/features/theme/themes/macro-light.ts"
  - "apps/web/src/index.css"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(web): refine split colors and dialog spacing

[#6958](https://github.com/macro-inc/macro/pull/6958), merged 2026-09-25.

## Symptom

Inactive splits became lighter in dark mode, reducing contrast with the active split.

## Root cause

The inactive split treatment did not lower the theme panel lightness.

## Fix

The split styling darkens inactive panels while preserving hue, and `themes/macro-light.ts` gives active panels a white surface. Sidebar, dialog, and calendar controls get updated dimensions and surfaces.

## How it was found

A UI review identified the contrast and spacing issues.

## Prevention

No new regression test added.

## Prior art

None found.
