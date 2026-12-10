---
pr: 626
title: "fix(crm): name pipeline records everywhere they appear"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/gantt/gantt-bar.tsx"
  - "apps/web/src/components/gantt/gantt-undated-chip.tsx"
  - "apps/web/src/features/database/components/database-board.test.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/components/database-table-notices.tsx"
  - "apps/web/src/features/database/components/database-table.test.tsx"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/timeline-bar-text.tsx"
  - "apps/web/src/features/database/primitives/record-actions.ts"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "apps/web/src/features/database/views/database-timeline-view.tsx"
  - "apps/web/tests/functional/database-board-names.spec.ts"
  - "apps/web/tests/functional/database-board-names/fixture.tsx"
  - "apps/web/tests/ui/database/grid.tsx"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr626-name-pipeline-records-everywhere-they-appear.md"
severity: user-facing
source: written
---

# fix(crm): name pipeline records everywhere they appear

[#626](https://github.com/macro-inc/macro-internal/pull/626).

## Symptom

In a pipeline titled by a company or person, a table row's Open button, the delete confirmation, the notice for a saved record the filters hide and the board's move announcement all called the record "Linked record". So did the timeline: its side labels, bars, undated chips and their touch menu buttons.

## Root cause

Each of these places built its text with `cellTitle`/`rowTitle`, which see only an entity's id and fall back to "Linked record"; the name lives only in the host's rendered mention. #617 fixed the board card's controls and the record dialog the same way, but left the other places that name a row.

## Fix

Each place renders `RowName`, the title cell's mention as the host draws it. Controls get their name through `aria-labelledby` from a screen-reader-only copy, as the board card does, so an avatar's initials stay out. `DatabaseTable` takes a `renderRowName` render prop instead of `getRowTitle`, the delete target and the move announcement keep the row rather than a string, and `Gantt.Bar` takes an optional `renderTitle`. A mention cuts its name off inside itself, so `Gantt.Bar` now counts text inside the title as cut; otherwise a short bar would never move the name beside itself.

## How it was found

The scoping of #617 listed every remaining place that read "Linked record" for a pipeline record.

## Prevention

`database-records-view.test.tsx` checks a company's name on the table row, the delete confirmation, the filtered-out notice and the timeline's bar, chip and menu buttons, and `database-board.test.tsx` the move announcement. `database-board-names.spec.ts` checks in Chrome that a person's table row, timeline bar, chip, menus and move announcement read the person's name without the avatar's initials, and that a short bar shows the name beside itself. All fail with the old code.

## Prior art

- [#617](https://github.com/macro-inc/macro-internal/pull/617): named board cards and the record dialog by the rendered mention; this change carries the same `RowName` and screen-reader copy to every other place a row is named.
- [#7454](https://github.com/macro-inc/macro/pull/7454): added pipelines on shared database storage, whose title column can be a company or person.
- [#7709](https://github.com/macro-inc/macro/pull/7709): shared the editor through a host API, where `renderMentionValue` is the only source of an entity's name.
