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
source: backfilled
---

# fix(crm): hide document Companies and Contacts without CRM access

[#12752](https://github.com/macro-inc/macro/pull/12752), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A document can hold the Companies and Contacts properties, as tasks and projects can. Since the previous change, a task's or project's panel leaves them out for someone who can't use CRM, but a plain document's panel still showed them, the company as "Unknown company", and so did the panels of files (PDFs, images and other uploads).

## Fix

- **Markdown documents.** The Markdown panel's rows hook, `useMarkdownPanelRows` (`block-md/component/sidepanel/markdown-panel-rows.ts`, renamed from `task-default-properties.ts`, `useTaskPanelRows`), now covers both kinds of Markdown item. It returns the `EntityPropertiesSection` props to spread: the default rows, which only a task gets, and, for both kinds, `hidePropertyDefinitionIds` and Add property's hidden list from `useCrmRecordRows`. The panel used to pass the hidden list only when the item was a task. The panel and its test now spread the same bundle, so the test runs the wiring the panel uses.
- **Title row.** `InlineTaskProperties` leaves pinned Companies and Contacts pills out on plain documents too, by the same check, and the Add property button under a document's title (tasks have none) no longer offers them (`selectorHiddenDefinitionIds`), so nobody without CRM access can add or pin one there. The pins stay stored.
- **Files.** The file panels (`FileSidePanelSections`: Drive's file details, and opened image and other files) had no CRM check at all. They spread `useCrmRecordHiddenRows`, a small helper beside `useCrmRecordRows` that gives a panel with no CRM rows of its own the same hidden list and Add property list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/side-panel/FileSidePanelSections.test.tsx`
- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`
- `apps/web/src/features/block-md/component/sidepanel/markdown-panel-rows.test.tsx`

## Prior art

_not recorded_
