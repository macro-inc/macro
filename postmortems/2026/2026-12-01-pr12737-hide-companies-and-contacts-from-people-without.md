---
pr: 12737
title: "fix(crm): hide Companies and Contacts from people without CRM access"
date: 2026-12-01
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/projects.mdx"
  - "apps/docs/product/tasks.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/task-default-properties.test.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/task-default-properties.ts"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-record-properties.ts"
  - "apps/web/src/features/crm/record-projects-adapter.test.tsx"
  - "apps/web/src/features/projects/context/projects-context.tsx"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/projects.tsx"
  - "apps/web/src/features/projects/views/shared/project-workspace-layout.test.tsx"
  - "apps/web/src/features/projects/views/shared/project-workspace-layout.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/side-panel/properties/PropertyRowActions.tsx"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(crm): hide Companies and Contacts from people without CRM access

[#12737](https://github.com/macro-inc/macro/pull/12737), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Companies and Contacts rows on a task or project were gated only while empty: the panel added its empty rows for people who can use CRM, but a row that already held a value, or had held one, showed to everyone, the company as "Unknown company" for someone without CRM access. And on a phone, removing a row's last value left the empty row with a red trash icon, where desktop shows the plain empty row.

## Fix

- **One gate for set and empty rows.** `useCrmRecordRows` (`crm/crm-record-properties.ts`, replacing `useCrmRecordDefaultProperties`) returns the empty rows for people who can use CRM and, for everyone else, the two definitions to leave out, from the same `useCanUseCrm` check. The task panel (`useTaskPanelRows`) and the project panel (through `ProjectsContext.crmRecordRows`) pass those to `EntityPropertiesSection`'s existing `hidePropertyDefinitionIds`, which drops fetched rows before the defaults merge. A projects host that supplies no CRM leaves them out too.
- **Add property** offers neither definition to someone who can't use CRM, since a row added there would stay hidden.
- **Title pills.** A task's pins live in the document, so someone who can use CRM can pin Companies below the title for everyone. `InlineTaskProperties` leaves those pills out by the same check. The pins stay stored: pinning or unpinning another property keeps ids it doesn't list.
- **Emptied rows.** `EntityPropertiesSection` already treated a default placeholder as having nothing to remove. A default row whose value is now empty (removed with its chip's X, saved as no value) counts as that placeholder too, so it shows no trash on touch and none on hover on desktop. It applies to every default row (Project, Start Date, Companies, Contacts); rows added through Add property can still be removed while empty. A Companies or Contacts placeholder can't be pinned, so an emptied one offers no pin either, unless it is pinned, so it can still be unpinned (`unpinnablePlaceholder` on `PropertyRowActions`). Project and Start Date placeholders can be pinned and keep their pin.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`
- `apps/web/src/features/block-md/component/sidepanel/task-default-properties.test.tsx`
- `apps/web/src/features/crm/record-projects-adapter.test.tsx`
- `apps/web/src/features/projects/projects.test.tsx`
- `apps/web/src/features/projects/views/shared/project-workspace-layout.test.tsx`

## Prior art

_not recorded_
