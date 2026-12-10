---
pr: 618
title: "fix(crm): free a person's email and company editor once the save lands"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/contact-email-property.tsx"
  - "apps/web/src/features/crm/queries/contact-edit.test.ts"
  - "apps/web/src/features/crm/queries/contact-edit.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr618-free-a-person-s-email-and-company-editor-once-the-save-lands.md"
severity: user-facing
source: written
---

# fix(crm): free a person's email and company editor once the save lands

[#618](https://github.com/macro-inc/macro-internal/pull/618).

## Symptom

After removing or adding a person's email address on dev, the address list updated at once but Add email stayed busy and opened nothing for another 3.6 s on desktop and about 9 s on a phone.

## Root cause

`editContact` awaited `refresh(false)`, a re-read of every list that can hold the contact (Soup lists, contact lists, quick access, pipeline previews), before resolving the mutation the editor waits on. Dev traces showed the server save at 0.1–0.4 s and the record updated about 50 ms later, then 1.2–3 s (up to 8 s, once 28 s) of list refresh, mostly a Soup page read.

## Fix

The edit resolves once the record and the normalized cache show the committed change and runs the list refresh in the background. Conflict recovery, where the record could not be patched, still waits for the lists and a primary read so the next edit starts from the server's state. The shared refresh layers already keep overlapping edits ordered.

## How it was found

Reported from a dev walk of the CRM; per-phase timings came from the `crm.contact_edit` spans in dev traces.

## Prevention

A unit test holds the list refresh and checks that the edit resolves with the record already showing the change; it times out without the fix.

## Prior art

- #8786 (fix(calendar): finish edits and deletes once the provider accepts them): the same awaited-refresh pattern on calendar writes; it also guarded against an older refresh landing over a newer write, which the CRM refresh layers already do.
- #13794 (fix(calendar): close the new event form when the provider answers): `onSettled` refetches held the form busy; resolved on the committed write.
- #609 (fix(crm): keep keyboard focus in the company picker while a chosen company saves): the company editor's focus while saving, unchanged by an earlier resolve.
