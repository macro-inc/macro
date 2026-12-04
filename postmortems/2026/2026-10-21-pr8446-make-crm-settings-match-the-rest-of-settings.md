---
pr: 8446
title: "fix(crm): make CRM settings match the rest of Settings"
date: 2026-10-21
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/stage-icon.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/core/team-config.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/primitives/stage-editor.ts"
  - "apps/web/src/features/crm/primitives/team-config.ts"
  - "apps/web/src/features/crm/queries/team-config.ts"
  - "apps/web/src/features/crm/views/crm-settings.test.tsx"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/use-crm.ts"
  - "apps/web/src/features/settings/core/settings-search.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(crm): make CRM settings match the rest of Settings

[#8446](https://github.com/macro-inc/macro/pull/8446), merged 2026-10-21.

## Symptom

CRM settings described deal stages in terms of a board that had been removed and exposed obsolete closed-stage settings.

## Root cause

The settings UI still used stage terminology and permissions from the earlier board design.

## Fix

Update the CRM settings to describe the team stage set used by companies and new pipelines. Remove the dead closed-stage setting and align the controls with the shared settings layout.

## How it was found

Pilot feedback called out the appearance and relevance of the settings page.

## Prevention

Updated `crm/views/crm-settings.test.tsx`.

## Prior art

- [#7787](https://github.com/macro-inc/macro/pull/7787): Removed the company board that the obsolete closed-stage behavior served.
