---
pr: 526
title: "fix(crm): read an open record again when its split comes forward or its emails fail"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/recent-emails.tsx"
  - "apps/web/src/features/crm/views/record-refresh.test.ts"
  - "apps/web/src/features/crm/views/record-refresh.ts"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr526-read-an-open-record-again-when-its-split-comes-forward-or-its-emails-fail.md"
severity: user-facing
source: written
---

# fix(crm): read an open record again when its split comes forward or its emails fail

[#526](https://github.com/macro-inc/macro-internal/pull/526).

## Symptom

A team member had a company or person open in a split while an admin archived
it. The list in another split dropped the row and the record's Recent emails
showed "Couldn't load this list", but the record kept its old name and details
until the member reloaded. Only then did the unavailable state from #280 show.

## Root cause

Archiving sends other clients nothing: `set_company_hidden` and
`set_contact_hidden` write SQL only, and Soup realtime does not retire CRM rows
for viewers who lose them. The list and Recent emails changed only because
something re-read them. The record view reads `crmKeys.company(id)` /
`crmKeys.contact(id)` with a one-minute stale time, the app turns off refetch on
window focus, and focusing the split that already shows a record does not
remount it, so nothing read the record again.

## Fix

The record views read their record again when they open over a cached copy,
each time their split comes forward, and once each time Recent emails starts
failing. The existing ready gate turns a member's denied read into the
unavailable state, keeps the archived record for admins, and keeps the loaded
record through transient errors.

## How it was found

A two-account dev walk of the record unavailable state: one account archived a
record that the other had open in a split.

## Prevention

`crm-record-unavailable.spec.ts` covers phone and desktop for both records. A
Recent emails failure after access is lost switches the record to unavailable
with one read, and Try again recovers. A failure while the record still reads
costs one read and no more, even when the section remounts. Reopening over a
cached copy after access is lost shows the unavailable state. A record whose
split goes to the background and comes forward reads once more, and turns
unavailable when access is gone. All sixteen fail against the previous views;
`record-refresh.test.ts` covers the same triggers in isolation. The live push
on archive is separate backend work.

## Prior art

- [#280](https://github.com/macro-inc/macro-internal/pull/280)
  (`postmortems/2026/2026-12-09-pr280-show-unavailable-state-for-failed-company-and-contact-pages-on-phones.md`):
  added the ready gate that drops a record on an access error; this fix only
  makes the record read again so the gate can act.
- [#13355](https://github.com/macro-inc/macro/pull/13355)
  (`postmortems/2026/2026-12-04-pr13355-land-on-a-still-shared-pipeline-when-access-is-revoked.md`):
  a pipeline left open after access was revoked; a view decides from a read the
  server confirmed, not from cached state.
- [#13041](https://github.com/macro-inc/macro/pull/13041)
  (`postmortems/2026/2026-12-02-pr13041-stop-rereading-cached-data-on-unrelated-activity.md`):
  removed broad re-reads on focus and idle activity; the read here is keyed to
  one record and fires only when the person brings it forward.
