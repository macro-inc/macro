---
pr: 617
title: "fix(crm): reach pipeline views on phones and name board cards by record"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/kanban/kanban.tsx"
  - "apps/web/src/features/block-database/database-page-controls.tsx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/src/features/database/components/database-board.test.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/components/record-panel.tsx"
  - "apps/web/src/features/database/components/row-name.tsx"
  - "apps/web/src/features/database/core/table.ts"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/tests/functional/database-board-names.spec.ts"
  - "apps/web/tests/functional/database-board-names/fixture.tsx"
  - "apps/web/tests/functional/database-board-names/index.html"
  - "apps/web/tests/functional/pipeline-actions-focus.spec.ts"
  - "apps/web/tests/functional/pipeline-actions-focus/fixture.tsx"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr617-reach-pipeline-views-on-phones-and-name-board-cards-by-record.md"
severity: user-facing
source: written
---

# fix(crm): reach pipeline views on phones and name board cards by record

[#617](https://github.com/macro-inc/macro-internal/pull/617).

## Symptom

On a 390 px phone, a CRM pipeline's view tabs (All records, Board view and the new-view control) sat under the floating CRM tab strip and could not be tapped, so a pipeline opened in its table had no way to reach its board. On boards titled by a company or person, each card's Open, Move and Drag buttons and the record details dialog were named "Linked record" instead of the record's name.

## Root cause

The CRM workspace's phone header (`MobileListLayout`) floats over the content and publishes its height as `--mobile-content-inset-top`, which each view must pad by itself. `PipelineView` never did, so the database toolbar's first row started under the header. The pipeline also kept the desktop `DatabaseToolbar` on touch, where a Macro database page switches to the two-row `MobileDatabaseToolbar`.

The card's control names came from `cellTitle`, which knows only an entity's id and returns "Linked record" for an entity title; the name lives only in the host's rendered mention.

## Fix

`PipelineView` pads by the inset and zeroes it for its children, as `Block.tsx` does for database pages, and the pipeline toolbar uses `SingleTableToolbar`, which picks `MobileDatabaseToolbar` on touch like the database page's toolbar. Board card controls are labelled with `aria-labelledby` by a screen-reader-only copy of the rendered name inside the Open button (`RowName`), and the record panel's dialog title renders the same name. A `hidden` copy was tried first; Chrome reads every descendant of a hidden labelledby target, so a person's avatar initials joined the names.

## How it was found

A dev walk of CRM pipelines at phone width; the card names showed in the board's accessibility tree.

## Prevention

`pipeline-actions-focus.spec.ts` checks at 390x844 that the view tabs start below the floating header and take taps (Board view, All records, and a new view from View actions); it fails without the padding. `database-records-view.test.tsx` checks a company card's Open, Move and Drag names and the dialog's name; `database-board-names.spec.ts` checks in Chrome that a person card's names leave out the avatar's initials.

## Prior art

- [#12038](https://github.com/macro-inc/macro/pull/12038): fit database view tabs and controls on phones; the touch toolbar the pipeline now uses.
- [#8395](https://github.com/macro-inc/macro/pull/8395): reserved top chrome in CRM and detail views by padding the inset and zeroing it for children; pipelines were left out.
- [#13766](https://github.com/macro-inc/macro/pull/13766), [#13750](https://github.com/macro-inc/macro/pull/13750), [#13774](https://github.com/macro-inc/macro/pull/13774), [#13749](https://github.com/macro-inc/macro/pull/13749), [#4538](https://github.com/macro-inc/macro/pull/4538): the same missing-inset bug in other views; each view must pad by the floating header's height.
- [#8852](https://github.com/macro-inc/macro/pull/8852): earlier board card clarity fix; names were not covered.
