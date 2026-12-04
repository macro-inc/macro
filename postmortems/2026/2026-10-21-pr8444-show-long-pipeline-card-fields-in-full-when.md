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
source: backfilled
---

# fix(crm): show long pipeline card fields in full when expanded

[#8444](https://github.com/macro-inc/macro/pull/8444), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

An expanded pipeline card on a company or contact page cut long text fields (Next step, Contact, Notes, Stakeholders, Use case) to one line, so the only way to read them was to open each cell's editor. On a pipeline with 25+ fields, `Show less` sat at the bottom of a card taller than the view. On a narrow split preview, four fields per row squeezed every label and value into a sliver.

## Fix

- **Collapsed card is unchanged:** the first four fields, one line each, with `Show N more`.
- **Expanded card wraps text values** to their full length through a new `wrap` option on the shared `GridCell` (it swaps the display span's `truncate` for `wrap-break-word`). Editing still opens the same inline editor. Tables don't pass `wrap`, so they keep one-line cells.
- **The toggle moved into a card footer.** While the card is expanded, the footer is `sticky` to the bottom of the record scroller (above the mobile dock on touch), so `Show less` stays in sight wherever you are in the card. Collapsing scrolls the card back into view when it would otherwise sit above the viewport. `RecordOverview` gets matching `scroll-padding-top` so that scroll lands below the floating split chrome. The card drops `overflow-hidden`, which would block `sticky`; the header and footer round their own corners instead.
- **Narrow cards (< 32rem) show two fields per row** via a container query. Wide cards keep the existing four-per-row layout, where text gets twice the room of short values.
- CRM agent guide updated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/components/pipeline-entry-cards.test.tsx`

## Prior art

_not recorded_
