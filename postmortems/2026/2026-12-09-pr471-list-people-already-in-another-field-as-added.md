---
pr: 471
title: "fix(recipients): list people already in another field as added"
date: 2026-12-09
area: "recipients"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/email-recipient.ts"
  - "apps/web/src/features/email-compose/views/compose-recipients.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/features/universal-input/views/email-draft.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/core/component/recipient-highlight.ts"
  - "postmortems/2026/2026-12-09-pr471-list-people-already-in-another-field-as-added.md"
severity: user-facing
source: written
---

# fix(recipients): list people already in another field as added

[#471](https://github.com/macro-inc/macro-internal/pull/471).

## Symptom

In a reply's Cc field, typing the name of someone already in To offered that person first and highlighted them, so Enter or Tab added them a second time.

## Root cause

`markAlreadyAdded` (#11889) lists a recipient already in the field as added: dimmed, checked and disabled. It read only the field's own selection. To, Cc and Bcc are separate `RecipientSelector` instances, and none of them knew the others' recipients.

## Fix

`RecipientSelector` takes `addedElsewhere`, the recipients of the message's other fields, and lists a person in any of them as added. People are matched by address, so an address typed into To still matches the same person listed in Cc. A full address of theirs typed again is cleared instead of added. The new message composer, the reply and forward envelope, and the Universal Input email draft each pass their other fields.

## How it was found

A dev walk of the reply picker on test accounts: the reply's Cc offered the sender, already in To, as the first, highlighted suggestion.

## Prevention

`RecipientSelector.test.tsx` covers:
- a person in another field being skipped by the highlight and Enter;
- a person typed by address in another field matching the listed person;
- their full address typed again being cleared;
- the arrow key that opens an empty field starting below a person added elsewhere;
- a highlight leaving a row whose person is added in another field while the list is open.

All five fail on the previous code.

## Prior art

- [#11889](https://github.com/macro-inc/macro/pull/11889) `postmortems/2026/2026-11-23-pr11889-keep-added-recipients-when-their-name-is-typed.md`: introduced `markAlreadyAdded` for the field's own recipients; this extends it to the other fields.
- [#238](https://github.com/macro-inc/macro-internal/pull/238): calendar guest suggestions compute their exclusions from the whole form, not one field, the precedent followed here.
- [#9994](https://github.com/macro-inc/macro/pull/9994): `excludedIds` drops people at the query; the composer keeps them listed and disabled instead, so the person can see they are already a recipient.
