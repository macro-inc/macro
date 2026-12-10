---
pr: 727
title: "fix(crm): close an archive's confirmation once the record shows it"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/visibility-refresh.ts"
  - "apps/web/src/features/crm/queries/company-visibility.test.ts"
  - "apps/web/src/features/crm/queries/contact-visibility.test.tsx"
  - "apps/web/src/features/crm/queries/visibility-refresh.test.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr727-close-an-archive-s-confirmation-once-the-record-shows-it.md"
severity: user-facing
source: written
---

# fix(crm): close an archive's confirmation once the record shows it

[#727](https://github.com/macro-inc/macro-internal/pull/727).

## Symptom

Archiving or restoring a company from the Companies list kept its confirmation busy long after the save had landed. On dev the row left the list at 4.1 s, but the dialog closed only at 10.2 s on a desktop. In a phone-sized window the server answered at 1.1 s and the row left at 2.6 s, while the sheet stayed busy until a list re-read finished more than 20 s after the tap. On a company page, the Archive or Restore button also waited for a fresh read of the company before the record flipped.

## Root cause

The company and person archive mutations resolved only after their whole refresh had run:

- a fresh read of the company, for the people the server archives with it;
- the commit of those people to the normalized cache;
- the pipeline and property refreshes;
- every list re-read.

The list's confirmation awaits the mutation in its save, and the record page's control stays busy while the mutation is pending, so both waited on reads that only bring other lists up to date.

## Fix

The mutations now settle once the server has confirmed and the record and the normalized cache show the change. For a company, that means its own row is committed and its record queries are patched. The company read, which is still sent beside the write, the commit of the people, the pipeline and property refreshes and the list re-reads run afterwards under the same `crm.visibility_change.refresh` span through `fireAndForget`.

Because the people are now committed after the change settles, a second archive or restore can start first. Each company therefore keeps its newest change, and an older one whose company read answers late skips its people commit and the reads after it.

## How it was found

Found during the dev walk of the list's Archive progress (#622), using a request timing log in the page. It showed the write answered and the row gone seconds before the dialog closed, and the open request at the time was the post-write list re-read.

## Prevention

`company-visibility.test.ts` and `contact-visibility.test.tsx` each settle a mutation while the company read and a list re-read are still pending, and expect the record to show the change by then; both time out on main.

Other tests in `company-visibility.test.ts` pin the new order:

- the record's readers see the change before it settles;
- a superseded archive leaves the people to the newer restore;
- the Team tab, People list and restore refreshes still run, now waited for in the background.

## Prior art

- #618 (fix(crm): free a person's email and company editor once the save lands): the same cause and fix for the person editor. The save waited on every list that could hold the contact, and it now settles once the record and cache show the edit, with the list refresh fired and forgotten under its span.
- #647: a database save held its write queue for the read-back. The queue moves on once the write is answered, and only callers that need the read-back wait for it.
- #591 and macro #9502 (postmortems `2026-12-10-pr591-keep-a-companys-team-tab-and-person-cards-current.md`, `2026-11-04-pr9502-move-contact-visibility-actions-and-refresh-team.md`): an archive or restore must still re-read the Team tab it fills and the open person cards. Those reads now run in the background and are still tested.
- #613 and #622: sending the archive at once and showing the list's Archive in progress, which made the long wait visible.
