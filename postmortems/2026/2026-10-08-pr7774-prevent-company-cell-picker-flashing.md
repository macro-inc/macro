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
source: backfilled
---

# fix(crm): prevent company cell picker flashing

[#7774](https://github.com/macro-inc/macro/pull/7774), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a company cell in the Sales pipeline replaced its resolved label with an empty `@` editor while the picker faded and scaled into view. Keep the current label visible until typing starts and open the picker immediately in its final position.

## How it was found

_not recorded_

## Prevention

- 57 targeted tests passed across grid-cell behavior and previews, database mention adapters, the mentions menu, and floating positioning. The new label-lifetime regression failed before the fix.
- `bun run type-check` passed.
- `just check` passed (non-blocking complexity warnings).
- Verified in the local Sales pipeline: open a company cell, search for Linear, cancel with Escape, and reopen. Confirmed the label/grid stay mounted, the picker becomes visible only after positioning, and cancelling preserves the company and restores focus.

## Prior art

_not recorded_
