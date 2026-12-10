---
pr: 517
title: "fix(crm): word the pipeline import preview correctly and confirm trashing with Trash"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/core/pipeline-csv.ts"
  - "apps/web/src/features/crm/core/pipeline-csv.test.ts"
  - "apps/web/src/features/crm/primitives/pipeline-transfer.ts"
  - "apps/web/src/features/crm/views/pipeline-import.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
severity: user-facing
source: written
---

# fix(crm): word the pipeline import preview correctly and confirm trashing with Trash

[#517](https://github.com/macro-inc/macro-internal/pull/517).

## Symptom

Importing a contact CSV into a pipeline, where one cell held a valid and an invalid phone number, previewed "1 entry ready to import. Leaves 1 values empty that don't fit their column." The valid number was imported and the invalid one skipped, so nothing was left empty. Every count in the dialog used a fixed plural ("Skips 1 rows"), the dialog was hard-coded English, and the "Trash pipeline?" confirmation's button said "Delete".

## Root cause

The phone importer from #14636 reported refused numbers through the plan's `invalidCells`, the counter for values that don't fit a pipeline column, one per cell with any bad number. The preview rendered each count as `{n.toLocaleString()} rows` or `values`, an English phrase outside `t()`. The trash dialog left `DeleteDialog`'s default `deleteLabel`.

## Fix

The plan counts `invalidPhones` and `extraPhones` (valid numbers past a person's ten) apart from `invalidCells`. A pure `pipelineImportSummary` builds the preview lines from `t()` plural messages. The rest of the import dialog and its own errors moved to `t()`, since an untranslated surface is translated whole. The trash dialog passes a translated `deleteLabel` of "Trash", matching its title as the other CRM confirmations do.

## How it was found

Dev walk of the server-side phone validation (#480): a one-row CSV with a valid and an invalid number in the same cell.

## Prevention

`pipeline-csv.test.ts` asserts the counts for invalid and extra numbers and the exact singular and plural preview lines. It fails on the previous code, which has no `invalidPhones` and no summary.

## Prior art

- [#13805](https://github.com/macro-inc/macro/pull/13805) `postmortems/2026/2026-12-04-pr13805-write-the-end-times-lengths-in-the-interface-language.md`: durations built from English unit literals escaped `t()`; move the whole counted phrase into one plural message.
- [#13652](https://github.com/macro-inc/macro/pull/13652) `postmortems/2026/2026-12-04-pr13652-show-event-schedules-in-the-interface-language.md`: literals in a shared helper; each language needs its own message, not concatenated fragments.
- [#2092](https://github.com/macro-inc/macro/pull/2092) `postmortems/2026/2026-03-20-pr2092-adjust-plural-in-email-digest.md`: "1 unread messages" from a fixed plural noun, the same symptom in an email template.
