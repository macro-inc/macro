---
pr: 753
title: "fix(crm): archive or restore several companies or people at once"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-action-items.tsx"
  - "apps/web/src/features/crm/crm-hide-action.tsx"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/features/crm/views/record-row.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-entity-selection-toolbar.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-list-archive.spec.ts"
  - "apps/web/tests/functional/crm-list-archive/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr753-archive-or-restore-several-companies-or-people-at-once.md"
severity: user-facing
source: written
---

# fix(crm): archive or restore several companies or people at once

[#753](https://github.com/macro-inc/macro-internal/pull/753).

## Symptom

Companies and People let an admin select many rows, but Archive and Restore worked on one record at a time: the row menu offered them only when exactly one company was selected, the selection toolbar had only Merge, and a person had no row-menu archive at all. A team whose first email sync added many companies that aren't customers had to archive each one separately, which took longer than creating the records by hand.

## Root cause

The archive action was written for one company (`makeHideCompanyAction` acted on `entities[0]` and its menu item required `entities.length === 1`). When multi-select and the selection toolbar arrived for Merge, archive was not extended to the selection, and people were never given a list entry point.

## Fix

`makeRecordVisibilityAction` takes a selection of companies or of people and offers Archive for its visible records and Restore for its archived ones, from the row menus and the selection toolbar. One confirmation names the record or counts them; the per-record mutations run two at a time (the server serializes a team's visibility writes under its email-privacy lock), and failures keep the confirmation open on the records still to save. Restore skips people archived with their company after a fresh read. On a phone, the row sheet's Select starts a selection and taps then toggle rows.

## How it was found

Reported by a customer on 2026-11-19 and again on 2026-12-10, after their first email sync.

## Prevention

The `crm-list-archive` functional page now drives the action over companies and people with a selection: one confirmation archives three companies, a refused write leaves only that record to try again, a mixed selection offers both actions and a companies-and-people selection offers none, and a person archived with their company is skipped on Restore.

## Prior art

- macro-internal #737 (`2026-12-10-pr737-archive-a-company-with-one-tap-from-a-phone-s-row-actions.md`): a sheet item must open the confirmation and return. The bulk items and the phone Select keep that.
- macro-internal #622 (`2026-12-10-pr622-show-a-list-archive-in-progress-until-the-server-confirms-it.md`): `confirmDialog`'s `save` keeps the confirmation pending and open for a retry; the bulk run reuses it instead of a toast.
- macro-internal #727 (`2026-12-10-pr727-close-an-archive-s-confirmation-once-the-record-shows-it.md`): the mutations settle once the record shows the change and refresh lists in the background, so N writes don't wait on N refreshes.
- macro-internal #613 (`2026-12-10-pr613-send-an-archive-at-once-and-keep-it-alive-through-a-reload.md`): each write goes out first with `keepalive`; the bounded loop keeps that order and the tiny bodies stay within keepalive limits.
- macro #2675 (`2026-04-20-pr2675-bulk-marking-emails-as-done-happens-in-parallel.md`): the soup bulk precedent fans out per item without a cap or partial-failure handling; this one bounds concurrency and retries only the failures.
