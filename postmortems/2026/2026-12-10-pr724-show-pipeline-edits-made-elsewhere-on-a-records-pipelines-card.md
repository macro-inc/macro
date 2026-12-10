---
pr: 724
title: "fix(crm): show pipeline edits made elsewhere on a record's Pipelines card"
date: 2026-12-10
area: "crm"
crates: []
paths:
  - "apps/web/src/features/crm/pipeline-entries-adapter.tsx"
  - "apps/web/src/features/crm/primitives/pipeline-entry-cells.ts"
  - "apps/web/src/features/crm/primitives/pipeline-entry-cells.test.ts"
  - "apps/web/src/features/crm/primitives/pipeline-poll.ts"
  - "apps/web/src/features/crm/queries/pipeline-entries.ts"
  - "apps/web/src/features/crm/queries/pipeline-entries.test.ts"
  - "apps/docs/product/crm.mdx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr724-show-pipeline-edits-made-elsewhere-on-a-records-pipelines-card.md"
severity: user-facing
source: written
---

# fix(crm): show pipeline edits made elsewhere on a record's Pipelines card

[#724](https://github.com/macro-inc/macro-internal/pull/724).

## Symptom

On a company's page, the Pipelines card kept showing two deals' old stages for several minutes while another browser moved them to new stages; it updated only on reload.

## Root cause

The card read its entries once, when it opened, and again only after one of its own saves. Nothing told it about a change made in the pipeline, on another device or by the agent. The pipeline's table learns of such changes by reading its rows again every 5 s; the card had no such read.

## Fix

The card reads its entries again on the table's 5 s poll (`createPipelinePoll`), with the table's rule: no read while one is still out or while one of the card's saves is in flight. Two cases that the old one-shot read never met now come up on every poll. A failed read used to empty the card's entries, which hid the card and closed an editor open in it; the entries now keep the last rows read, as the table does. A poll already out when a save commits reads the old value, and urql gives its answer to every reader of the query, including the read after the save, so the saved value could flip back; the card now keeps each value it saved and shows it while the rows on screen come from a read sent before the save, compared by send order.

## How it was found

A dev walk of #660 edited a company's deals from a second browser while the company's page stayed open in the first; the agent in that window read the new stages while the card still showed the old ones.

## Prevention

`pipeline-entry-cells.test.ts` drives the card's query against a server that answers when told: polls skip a turn while a read or save is out, a failed poll keeps the cards (fails if a failed read empties them), a poll sent before a save keeps the saved value whether it answers before or after the save's own read (fails if the value is dropped when that read settles), and a client without the on-device cache shows edits made elsewhere after a save.

## Prior art

- #628 (keep a pipeline edit until it is saved or shown as failed): the same 5 s poll lost edits when it read during a save; the card reuses its rule of skipping a turn while a write is in flight.
- #4867 (stop stale fetches clobbering channel mark-read): a stale refetch overwrote an optimistic value; the client value stays until the server confirms it, as the card's saved value now does.
- #526 (read an open record again when its split comes forward): the record views' own re-read; it refetches the record, not its pipeline entries, and kept loaded data through transient errors.
- #7765 (keep cell previews mounted across unchanged polls): an unchanged poll keeps the same objects, so the card's cards and editors stay mounted across polls.
