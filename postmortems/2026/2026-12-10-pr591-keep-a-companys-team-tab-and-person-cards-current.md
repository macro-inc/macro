---
pr: 591
title: "fix(crm): keep a company's Team tab and person cards current through archive and restore"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/context/crm-sources.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/company-contacts.test.ts"
  - "apps/web/src/features/crm/queries/company-contacts.ts"
  - "apps/web/src/features/crm/queries/company-visibility.test.ts"
  - "apps/web/src/features/crm/queries/remote-edits.test.ts"
  - "apps/web/src/features/crm/queries/remote-edits.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/features/crm/views/archived-choice.test.ts"
  - "apps/web/src/features/crm/views/archived-choice.ts"
  - "apps/web/src/features/crm/views/company-contacts-section.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): keep a company's Team tab and person cards current through archive and restore

[#591](https://github.com/macro-inc/macro-internal/pull/591).

## Symptom

An admin who archived a company with its Team tab on Archived saw the tab
jump back to Visible and say the company had no contacts. A member with a
person's card open kept its CRM actions after a teammate archived the person,
or kept seeing none after a restore, unless a CRM view happened to be open;
a lookup that found no one stayed empty for up to a minute after a restore.
A member's Team tab flashed "Couldn't load contacts." on a teammate's restore
before the people came back.

## Root cause

The Team tab reset its Visible/Archived choice in a `createRenderEffect(on(...))`
over accessors of the company object. `on` reruns whenever a source notifies,
so every new company object reset the choice. The archive's own refresh
invalidated the tab of the state it filled without reading it again. The
realtime reader was registered only by CRM views, so a card open on its own
never re-read its lookup; and the reader matched lookups that found no one
by the restored company's domains or the person's primary address, though a
lookup matches any of a person's addresses and a company's patch names none
of its people. The Team list reported a failed read as failed until the next
read answered, so the read a restore starts showed the old failure; and a
refetch forgets that a failure was only a later page's, so a list whose next
page had failed swapped its rows for the failure while it was read again.

## Fix

The choice is a `createWritableMemo` over memos of the user, admin role, team
and company id, so only a changed value resets it. An archive or restore
reads again the company's open Team tab of the state it fills. A person
card's address lookup holds the same ref-counted reader as CRM views
(`holdRemoteCrmEdits`). A
visible person's patch, or a restore of a company the viewer did not hold as
visible, reads again every lookup that found no one. A failed Team list read
again reports pending, so the tab shows its skeleton, unless the last
settled failure was a later page's, whose loaded rows stay.

## How it was found

Code reading during review of the previous fix, then browser walks on a local
stack and on dev with an admin and a member, which showed the tab reset, the
card that did not follow, and the error flash.

## Prevention

`archived-choice.test.ts` fails when the choice resets on an edit to the
record. `company-visibility.test.ts` fails when an archive or restore leaves
the tab it fills unread. `remote-edits.test.ts` fails when a restore leaves a
lookup that found no one unread, and shows a card's release leaving a view's
reader running. `company-contacts.test.ts` fails when a failed list read
again reports its failure, or when a refetch after a failed page hides the
loaded rows.

## Prior art

- #553: made an archive or restore re-read teammates' Team lists and lookups;
  the other tab and lookups that found no one were still missed.
- #529: added the remote-edit reader; each query-keyed cache of a record
  needs its own re-read, and every surface showing one needs the reader.
- #9502: hide and restore first refreshed the company's Team list.
- #13722, #13613: state reset or effects reran on a new object with an
  unchanged identity; depend on the stable value.
