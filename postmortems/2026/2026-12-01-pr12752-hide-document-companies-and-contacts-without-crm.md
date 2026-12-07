---
pr: 12752
title: "fix(crm): hide document Companies and Contacts without CRM access"
date: 2026-12-01
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/docs.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/side-panel/FileSidePanelSections.test.tsx"
  - "apps/web/src/components/app/side-panel/FileSidePanelSections.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/markdown-panel-rows.test.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/markdown-panel-rows.ts"
  - "apps/web/src/features/block-md/component/sidepanel/task-default-properties.ts"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-record-properties.ts"
  - "apps/web/src/features/property/README.md"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(crm): hide document Companies and Contacts without CRM access

[#12752](https://github.com/macro-inc/macro/pull/12752), merged 2026-12-01.

## Symptom

Users without CRM access could still see Companies and Contacts in plain document or uploaded file properties.

## Root cause

The Markdown side panel applied hidden CRM rows only for tasks, and the generic file side panel lacked the exclusion.

## Fix

`useMarkdownPanelRows` applies CRM-hidden definitions to tasks and plain Markdown documents. `FileSidePanelSections.tsx` also hides those properties for other file types.

## How it was found

_not recorded_

## Prevention

`markdown-panel-rows.test.tsx`, `InlineTaskProperties.test.tsx`, and `FileSidePanelSections.test.tsx` cover CRM visibility.

## Prior art

- [#12737](https://github.com/macro-inc/macro/pull/12737): Hid the same properties in the task and project surfaces.
