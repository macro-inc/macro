---
pr: 1499
title: "fix(crm): show why Add contact refuses a row at the field it is about"
date: 2026-12-14
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/core/pipeline-record.ts"
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "postmortems/2026/2026-12-14-pr1499-show-why-add-contact-refuses-a-row-at-the-field-it-is-about.md"
severity: user-facing
source: written
---

# fix(crm): show why Add contact refuses a row at the field it is about

[#1499](https://github.com/macro-inc/macro-internal/pull/1499).

## Symptom

In a pipeline's **Add contact** dialog, adding a new person with no company chosen seemed to do nothing. The dialog had refused the row with "Choose a company for this contact", but at 1280x800 that message sat below the scrolled form, nothing scrolled to it, focus stayed on **Add contact**, and the company picker was not marked. **Add deal**'s refusals (a missing name, a missing stage field, a deleted option) and a refused save landed in the same place.

## Root cause

The dialog kept one error string and rendered it as a single alert after the last pipeline field, inside the scrolling body. The string carried no field, so no control could be marked or focused, and the alert's position depended on how many fields the pipeline has. Only the new company's domain was tied to its message, and that message also rendered at the bottom.

## Fix

`add-pipeline-record.tsx` keeps a refusal that names where it applies: a record field (name, email, domain, company, from `recordChoiceProblem`, which now returns the field), a deleted option's field, the stage's missing fields, or the row. The refused field is marked (`aria-invalid` and `aria-describedby`; a pipeline field's wrapper is a labelled group described by the message, since GridCell is shared), scrolled into view and focused; touch devices only scroll. Record and deleted-option messages show under their field. Missing stage fields, which can be several and far apart, are listed in one message pinned above the buttons, outside the scrolling fields, and the list follows the values until none is missing. A refused save and the stage-requirements load error show there too. The checks run top to bottom, so focus lands on the topmost refusal, and an edit clears only a refusal it can fix. CompanySelect takes optional `aria-invalid` and `aria-describedby` for its trigger. The form sets `noValidate`, as New contact does, so the dialog's own email message shows instead of the browser's bubble.

## How it was found

A dev check of a contact pipeline's Add contact at 1280x800: the alert's top was below the scroll area's bottom edge.

## Prevention

`add-pipeline-record.test.tsx` checks that a missing company, a refused email and missing stage fields each mark their field, describe it with the shown message, scroll it into view and take focus, and that the marks stay until their own field is fixed; each fails without the fix. The company-select browser suite checks the trigger's marking, description and failure colour, and that New contact's picker stays unmarked.

## Prior art

- #925 (keyboard focus in Add deal): the same dialog moves focus in a microtask and skips touch devices; refusals reuse that pattern and still focus **Add deal** after a refused save.
- #569 and #573 (phone, role and LinkedIn fields): mark a field invalid only for its own value problem; a refused save marks no field here.
- #430 and #592 (phone and LinkedIn checks): validate in the field, not only through the server's refusal.
- #1432 (Add deal's company list on a phone): this dialog's layout and viewport limits have hidden things before; checked here at 1280x800 and 390x844.
- #1464 and #1472 (email and domain examples): this dialog hand-builds the same fields as New contact and New company, so a fix in one doesn't reach the others; its email example now matches New contact's.
