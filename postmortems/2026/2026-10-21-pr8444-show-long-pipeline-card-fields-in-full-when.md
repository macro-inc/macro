---
pr: 8444
title: "fix(crm): show long pipeline card fields in full when expanded"
date: 2026-10-21
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/pipeline-entry-cards.test.tsx"
  - "apps/web/src/features/crm/components/pipeline-entry-cards.tsx"
  - "apps/web/src/features/crm/components/record-overview.tsx"
  - "apps/web/src/features/crm/pipeline-entries-adapter.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): show long pipeline card fields in full when expanded

[#8444](https://github.com/macro-inc/macro/pull/8444), merged 2026-10-21.

## Symptom

Expanded CRM pipeline cards truncated long values and could place Show less below the viewport. Narrow cards squeezed four columns into too little space.

## Root cause

`PipelineEntryCards` reused single-line grid cells in its expanded state and put the collapse action at the end of a non-sticky card.

## Fix

`pipeline-entry-cards.tsx` enables wrapping in `GridCell` for expanded fields, uses two columns on narrow cards, and keeps Show less in a sticky footer. Collapsing brings the card back into view when needed.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/components/pipeline-entry-cards.test.tsx` covers the updated card behavior.

## Prior art

None found.
