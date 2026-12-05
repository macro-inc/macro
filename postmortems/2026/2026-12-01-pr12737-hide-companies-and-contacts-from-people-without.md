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
source: enriched
---

# fix(crm): hide Companies and Contacts from people without CRM access

[#12737](https://github.com/macro-inc/macro/pull/12737), merged 2026-12-01.

## Symptom

People without CRM access could still see populated Companies or Contacts properties on
tasks or projects. On phones, clearing the final value could leave a delete control on
the empty default row.

## Root cause

The CRM access check only gated adding empty defaults. Persisted rows and inline pins
took separate rendering paths, and emptied defaults kept their populated-row actions.

## Fix

`apps/web/src/features/crm/crm-record-properties.ts` supplies both visible defaults and
definitions to hide. Task and project property panels and inline task pills use that
result, and the property section hides the remove action on emptied default rows.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx` and
`sidepanel/task-default-properties.test.tsx` cover the title and task panel. The project
workspace layout tests cover project properties.

## Prior art

None found.
