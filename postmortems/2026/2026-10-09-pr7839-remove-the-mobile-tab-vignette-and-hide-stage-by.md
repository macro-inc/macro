---
pr: 7839
title: "fix(crm): remove the mobile tab vignette and hide Stage by default"
date: 2026-10-09
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/features/crm/core/display-options.ts"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(crm): remove the mobile tab vignette and hide Stage by default

[#7839](https://github.com/macro-inc/macro/pull/7839), merged 2026-10-09.

## Symptom

A floating header fade covered the Companies tabs on iOS. The desktop Display options button had a border, and Stage appeared by default.

## Root cause

`componentRegistry.tsx` used the legacy Companies layout on touch. CRM also retained the old content inset and enabled Stage in the default display options.

## Fix

Companies uses the composable split layout, and `crm-workspace.tsx` removes the extra mobile inset. The Display options button uses a ghost style, and `display-options.ts` defaults Stage off.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7800](https://github.com/macro-inc/macro/pull/7800): Moved the Companies tab strip into its own view header.
