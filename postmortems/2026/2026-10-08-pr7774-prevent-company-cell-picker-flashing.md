---
pr: 7774
title: "fix(crm): prevent company cell picker flashing"
date: 2026-10-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/database-mentions.test.tsx"
  - "apps/web/src/features/block-database/database-mentions.tsx"
  - "apps/web/src/features/database/components/grid-cell.preview.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/floatWithElement.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/directive/floatWithElement.ts"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: enriched
---

# fix(crm): prevent company cell picker flashing

[#7774](https://github.com/macro-inc/macro/pull/7774), merged 2026-10-08.

## Symptom

Opening a company cell in the Sales pipeline flashed an empty editor and an animating picker in place of the current company label.

## Root cause

`GridCell` hid the resolved preview as soon as editing began, seeded the draft with an at sign, and used a mention menu that animated before initial positioning.

## Fix

Keep the current reference label and preview subscription until typing starts. Turn off animation in `DatabaseMentionPicker` and hide the floating menu until `floatWithElement` positions it.

## How it was found

_not recorded_

## Prevention

`grid-cell.preview.test.tsx`, `database-mentions.test.tsx`, `MentionsMenu.test.tsx`, and `floatWithElement.test.ts` cover label lifetime, animation, and positioning.

## Prior art

- [#7765](https://github.com/macro-inc/macro/pull/7765): Addressed retaining database cell previews across refreshes.
