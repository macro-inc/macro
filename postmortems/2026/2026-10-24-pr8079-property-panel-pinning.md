---
pr: 8079
title: "fix(web): property panel pinning"
date: 2026-10-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlinePropertyValue.test.tsx"
  - "apps/web/src/features/block-md/component/InlinePropertyValue.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-md/primitives/create-pinned-properties.ts"
  - "apps/web/src/features/property/context/PropertiesContext.tsx"
  - "apps/web/src/features/property/core/pinned-property-ids.ts"
  - "apps/web/src/features/property/editors/hooks/useInlineEditor.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.test.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/pinned-properties/pinnedPropertiesPlugin.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(web): property panel pinning

[#8079](https://github.com/macro-inc/macro/pull/8079), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`create-pinned-properties.ts` reads stored pin IDs and exposes pin actions from the Markdown side panel. `InlineTaskProperties.tsx` uses the pin configuration and can render a remove control on inline properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
