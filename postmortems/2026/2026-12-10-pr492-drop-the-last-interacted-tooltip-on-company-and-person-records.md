---
pr: 492
title: "fix(crm): drop the Last interacted tooltip on company and person records"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/record-last-interacted.tsx"
  - "apps/web/src/features/crm/views/company-header.tsx"
  - "apps/web/src/features/crm/views/contact-header.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "postmortems/2026/2026-12-10-pr492-drop-the-last-interacted-tooltip-on-company-and-person-records.md"
severity: user-facing
source: written
---

# fix(crm): drop the Last interacted tooltip on company and person records

[#492](https://github.com/macro-inc/macro-internal/pull/492).

## Symptom

Hovering **Last interacted** on a company or person record's Overview opened
its date and time tooltip a few hundred pixels to the right of the text, under
empty space. The line's English text was also hard-coded.

## Root cause

The shared `Tooltip` renders its trigger as a `div`. Both headers lay out their
rows in a `flex flex-col` column, whose default `align-items: stretch` widened
that `div` to the full column. Kobalte centres the tooltip under its trigger, so
it centred under the stretched wrapper. The `self-start` on the inner `span`
only aligned the text inside the wrapper.

## Fix

The tooltip is removed, as asked, and the relative date stays on the line. Both
headers render one `RecordLastInteracted` component, and its text comes from
`crmRecord.lastInteracted`.

## How it was found

Internal product feedback while using company records.

## Prevention

`crm-record-unavailable.spec.ts` hovers the line on a desktop company and person
record, advances Playwright's clock past the tooltip's 400 ms open delay, and
expects no tooltip. Both cases fail against the previous headers. The shared
`Tooltip` trigger still stretches inside flex columns; that is reported
separately rather than changed here.

## Prior art

- [#13808](https://github.com/macro-inc/macro/pull/13808)
  (`postmortems/2026/2026-12-04-pr13808-remove-redundant-tooltips-across-views.md`):
  removed tooltips across views, including CRM ones, rather than repositioning
  them.
