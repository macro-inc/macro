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
source: backfilled
---

# fix(web): refine split colors and dialog spacing

[#6958](https://github.com/macro-inc/macro/pull/6958), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Refine split contrast and control spacing from the UI review, keeping the changes small and theme-aware.

## How it was found

_not recorded_

## Prevention

- `just check` passed (existing warning-only lint findings remain).
- `bun run type-check` passed.
- Calendar property-pill test and theme token/validation tests: 39 passing tests.
- Browser verified light/dark split colors, focus changes, matching outer background, icon dimensions, command padding/autofocus, and calendar dropdown appearance/interaction.

## Prior art

_not recorded_
