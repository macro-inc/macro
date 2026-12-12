---
pr: 1195
title: "fix(crm): show only a fresh Who can see this answer and close new records with one Escape"
date: 2026-12-12
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/context/crm-sources.ts"
  - "apps/web/src/features/crm/queries/record-privacy.ts"
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
severity: user-facing
source: written
---

# fix(crm): show only a fresh Who can see this answer and close new records with one Escape

## Symptom

On a company, Who can see this refused Just me because someone else had a
person under it. After that person left the company, reopening the menu still
refused Just me until a reload. The fresh answer arrived about 30 ms after the
stale one. When the read failed, the stale refusal stayed, with no sign that
it couldn't be checked.

New contact, opened from a company's Team tab with the mouse, sometimes needed
two Escapes to close. New company could do the same.

## Root cause

The privacy menu's source showed whatever its query held: the cached answer
from the last open, until the new read replaced it. Its failure row needed the
query to hold no data, so a failed reopen kept the old answer instead.

The create dialogs' Close button can land right under the pointer that clicked
their opener, such as the Team tab's Add contact. The browser's hover update
then opens Close's "Close" tooltip after its 400 ms delay. Kobalte's tooltip
content is a dismissable layer, so as the top layer it takes the first Escape.
Whether the hover update arrives in time is a race, so the bug came and went.

## Fix

`createRecordPrivacySource` notes when the menu opens and counts only data or
an error read since then. Until then the menu shows its loading row, and after
a failed read its Try again row. A read in flight also shows as loading, so
Try again visibly reads again while an older failure is still on the query.

New company and New contact drop the Close button's tooltip, which only
repeated its label, as the add-to-pipeline dialog's Close already did.

## How it was found

A dev walk of private CRM records. The privacy timing was then reproduced on
dev with a throwaway person and a page-level fetch wrapper returning 503, and
the tooltip by tracing which layer handled the Escape.

## Prevention

- crm-record-privacy has two new tests. In one, Just me is refused on one open
  and allowed on the next; in the other, a later read fails, a reopen reads
  again, and Try again reads again. Both use held reads, and they fail on the
  old code: the stale refusal shows, the failure row never appears, and Try
  again shows no loading row.
- crm-create-focus hovers Close past the tooltip delay on a fake clock and
  needs one Escape to close and give focus back. With the tooltip in place it
  fails.

## Prior art

- #1134 added the Try again row for a privacy read that can't be checked: an
  older cached answer bypassed that row, so the row has to judge only this
  open's reads.
- #1169 runs the first-item highlight again when the menu leaves loading;
  every reopen now passes through loading, so reopens behave like first opens.
- #13696 found that Kobalte's tooltip layer takes the top Escape inside a
  dialog: any tooltip open in a dialog costs an extra Escape.
- #14291 keeps a pressed control's tooltip hidden until the pointer leaves:
  that covers only the pressed control, not a new one that appears under the
  resting pointer.
- #994 removed tooltips that repeat what their control already shows: Close
  carries its label already.
