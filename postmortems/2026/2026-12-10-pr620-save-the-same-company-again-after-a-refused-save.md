---
pr: 620
title: "fix(crm): save the same company again when it is chosen after a refused save"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/components/contact-company-property.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/tests/functional/crm-contact-company.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr620-save-the-same-company-again-after-a-refused-save.md"
severity: user-facing
source: written
---

# fix(crm): save the same company again when it is chosen after a refused save

[#620](https://github.com/macro-inc/macro-internal/pull/620), opened 2026-12-10.

## Symptom

On a person's page on desktop, when the Company picker's save was refused,
choosing the same company again, by Enter or by click, did nothing. Only the
Retry button under the message saved it again.

## Root cause

The shared entity picker's single-select toggle reports a choice of the row
that is already selected as an empty selection. After a refusal the refused
company stays selected in the picker, so choosing it again arrived as an empty
selection, and the company field returned early on one, since an empty
selection is not a request to unlink the company.

## Fix

While a refusal shows, the field reads an empty selection as a retry of the
refused company, the same save Retry makes. The picker is unchanged, since
task Project clearing relies on its toggle. Touch already retried: tapping the
row keeps the choice, and Done saves it.

## How it was found

Walking #609 on dev: after a forced refusal, choosing the same company again
sent no request.

## Prevention

The CRM record test page now provides the picker's quick-access list and
channel directory, with a mode whose company saves are refused and counted.
`crm-contact-company.spec.ts` chooses the same company twice by keyboard and
by pointer and expects a second save; both cases fail without the fix. The
CRM README states the retry next to the picker's focus rule.

## Prior art

- [#609](https://github.com/macro-inc/macro-internal/pull/609)
  `postmortems/2026/2026-12-10-pr609-keep-keyboard-focus-in-the-company-picker-while-it-saves.md`:
  kept focus in the picker through a refusal, which is what makes choosing
  the row again the natural next step; it had no functional test because no
  test page provided the picker.
- [#9112](https://github.com/macro-inc/macro/pull/9112)
  `postmortems/2026/2026-10-29-pr9112-clear-the-project-when-the-selected-one-is.md`:
  task Project clearing depends on the same toggle reporting an empty
  selection, so the consumer, not the picker, decides what one means.
- [#11979](https://github.com/macro-inc/macro/pull/11979)
  `postmortems/2026/2026-11-24-pr11979-go-to-the-split-already-showing-a-contact-s.md`:
  the field's company link and split navigation, left as they are.
