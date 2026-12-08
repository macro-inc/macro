---
pr: 5308
title: "fix(web): use one placeholder token for every text input"
date: 2026-07-30
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-automation/component/automationUtils.ts"
  - "apps/web/src/features/block-code/component/CodeFileTypeChip.tsx"
  - "apps/web/src/features/block-pdf/component/PageNumberInput.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/companies/CompanyViewsMenu.tsx"
  - "apps/web/src/features/onboarding/MobileWebWelcome.tsx"
  - "apps/web/src/features/property/tags/TagEditorDialog.tsx"
  - "apps/web/src/features/settings/Account.tsx"
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/settings/Crm.tsx"
  - "apps/web/src/features/settings/Team.tsx"
  - "apps/web/src/features/team-invitations/invite-modal.tsx"
  - "apps/web/src/features/theme/components/ThemeEditor.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/FindBar.tsx"
severity: user-facing
source: enriched
---

# fix(web): use one placeholder token for every text input

[#5308](https://github.com/macro-inc/macro/pull/5308), merged 2026-07-30.

## Symptom

Placeholder text looked inconsistent across web app inputs.

## Root cause

Input classes mixed multiple ink colors, a fixed-alpha color, and an undefined faint token.

## Fix

Inputs such as `CodeFileTypeChip.tsx` and `PageNumberInput.tsx` use `placeholder:text-ink-placeholder`. The shared token also replaces the other placeholder colors across the affected inputs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
