---
pr: 803
title: "fix(crm): say person in a person's empty Emails tab and correct the record list Tab guide"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/web/tests/email-e2e/full-stack-crm.spec.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/elsewhere.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr803-say-person-in-a-person-s-empty-emails-tab-and-correct-the-record-list-tab-guide.md"
severity: user-facing
source: written
---

# fix(crm): say person in a person's empty Emails tab and correct the record list Tab guide

[#803](https://github.com/macro-inc/macro-internal/pull/803).

## Symptom

A person's empty Emails tab said "No emails with this contact yet." (and the
signal and inbox variants) while the record, its archive dialogs and the rest
of the CRM call them a person. The CRM agent guide said links and reference
pills inside a record list's rows keep their own Tab stops, which a keyboard
walk of a company record on dev did not bear out.

## Root cause

The empty-state strings kept the older "contact" wording when the CRM renamed
contacts to people. The guide line was written from the grid's DOM, where the
in-row links have `tabIndex=0`, without pressing Tab on a record: the record
pane's section hotkey takes Tab and Shift+Tab from the focused list, so the
links are never reached from the keyboard there. Sales activity's lists have
no sections, and there Tab does go on to the links.

## Fix

The four English strings say "person", the email end-to-end pins follow, and
the guide describes Tab on a record and in Sales activity as observed.

## How it was found

The dev walk of the record list keyboard change pressed Tab from a record's
Emails list and landed on the next section instead of a row's link.

## Prevention

A guide line about focus order is checked by pressing the keys on the surface
it describes, not by reading `tabIndex` values.

## Prior art

- [#631](https://github.com/macro-inc/macro-internal/pull/631)
  `postmortems/2026/2026-12-10-pr631-open-a-record-s-emails-from-the-keyboard-and-say-what-its-empty-emails-tab-shows.md`:
  added the keyboard behavior and the guide line this corrects.
