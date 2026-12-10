---
pr: 574
title: "fix(crm): read a record again when a list on any of its tabs fails"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/primitives/list-failure.ts"
  - "apps/web/src/features/crm/record-projects-adapter.test.tsx"
  - "apps/web/src/features/crm/record-projects-adapter.tsx"
  - "apps/web/src/features/crm/record-tasks-adapter.tsx"
  - "apps/web/src/features/crm/views/company-contacts-section.tsx"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/company-emails-section.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/contact-emails-section.tsx"
  - "apps/web/src/features/crm/views/recent-emails.tsx"
  - "apps/web/src/features/crm/views/record-associations.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "apps/web/src/features/crm/views/record-refresh.test.ts"
  - "apps/web/src/features/crm/views/record-refresh.ts"
  - "apps/web/src/features/projects/projects.tsx"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr574-read-a-record-again-when-a-list-on-any-of-its-tabs-fails.md"
severity: user-facing
source: written
---

# fix(crm): read a record again when a list on any of its tabs fails

[#574](https://github.com/macro-inc/macro-internal/pull/574).

## Symptom

A member had a person open on its Emails tab when an admin archived the
person. The tab showed "Couldn't load this list." and its Try again failed
every time with "CRM record not found", while the person's header and actions
stayed on screen. The record only turned unavailable once the member went back
to Overview. Team, Files, Tasks, Projects and Calls behaved the same way.

## Root cause

Archiving sends teammates nothing, so an open record learns it is gone only
by reading itself again. #526 made it do that when its split comes forward,
when it opens over a cached copy, and when Overview's Recent emails starts
failing. No other list reported its failure, and each tab owns its source, so
the record view never heard that a tab's list was failing. A list that had
already failed once while its record still read also stayed failed through
later refetches (TanStack keeps `isError` while data exists), so even a
failure check on the list would see no new failure after the archive.

## Fix

Every list a record view shows reports when it starts failing: each tab's
list (Emails, Team, Files, Tasks, Projects, Calls) and References in the
details panel. Its Try again reads the record too. The record view reads the
record once, sharing a read already under way, and the ready gate from #280
decides as before: a member gets the unavailable state, an admin the archived
record, and a record that still reads keeps the list's own error and Try
again. The Projects tab reports through an `onFailure` on
`CrmRecordProjectsList`, its CRM-only host in the projects feature.

## How it was found

The two-account dev walk of #526: a member kept an archived person open on
its Emails tab while the admin archived it.

## Prevention

`crm-record-unavailable.spec.ts` now fails each list in turn. On a phone, for
every tab of both records, the record turns unavailable with one read once
the tab's list fails after access is lost. On desktop the same holds for
Emails and for References in the details panel. A Files failure while the
record still reads costs one read and keeps the list's Try again, and that Try
again turns the record unavailable after access is lost. All of these fail
against the previous views. `record-projects-adapter.test.tsx` covers the
Projects host's report for a failed first read and a failed refresh over
loaded rows, and `record-refresh.test.ts` covers the shared read.

## Prior art

- [#526](https://github.com/macro-inc/macro-internal/pull/526)
  (`postmortems/2026/2026-12-10-pr526-read-an-open-record-again-when-its-split-comes-forward-or-its-emails-fail.md`):
  added the re-read on a Recent emails failure; this fix extends the same
  trigger to every list on the record.
- [#280](https://github.com/macro-inc/macro-internal/pull/280)
  (`postmortems/2026/2026-12-09-pr280-show-unavailable-state-for-failed-company-and-contact-pages-on-phones.md`):
  the ready gate that drops a record only on an access or not-found error, so
  an extra read after a transient list failure keeps the record.
- [#13958](https://github.com/macro-inc/macro/pull/13958)
  (`postmortems/2026/2026-12-04-pr13958-resume-email-sync-when-restoring-a-company.md`):
  a record's lists and the record itself go stale separately; re-read the
  record when what its lists depend on changes.
- [#13355](https://github.com/macro-inc/macro/pull/13355)
  (`postmortems/2026/2026-12-04-pr13355-land-on-a-still-shared-pipeline-when-access-is-revoked.md`):
  after access is revoked, a view decides from a read the server confirmed,
  not from cached state.
