---
pr: 601
title: "fix(crm): keep reopened person cards and failed Team lists current"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/queries/company-contacts.test.ts"
  - "apps/web/src/features/crm/queries/company-contacts.ts"
  - "apps/web/src/features/crm/queries/contacts.test.tsx"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): keep reopened person cards and failed Team lists current

[#601](https://github.com/macro-inc/macro-internal/pull/601).

## Symptom

A person card reopened within a minute of a teammate's archive or restore,
made while no card or CRM view was open, still offered **Open contact** for an
archived person, or still offered none for a restored one. A company's Team
list switched to another filter or search could briefly show rows from a list
whose last refresh had failed, instead of its skeleton, and a Team list whose
read had failed showed its old rows as current after one's own edit of a person
in it.

## Root cause

The realtime reader that keeps a card's address lookup current runs only
while a card or CRM view holds it, and the lookup keeps an answer for 60 s, so
a change that arrived while nothing held the reader was never applied to the
cached answer a reopened card showed. On the Team list, the flag saying the
last failure was only a later page's kept its value while a new list was
fetching, so a list switched to took another list's answer, and a new search
borrowed the previous list's rows as placeholder rows even when that list's
last read had failed. The patch an edit applies to cached Team lists wrote them
with `setQueryData`, which records a successful read, so it cleared a failed
list's error.

## Fix

A card reads its lookup again each time it opens (`refetchOnMount: 'always'`),
as a record view does when it opens over a cached copy. The Team list keeps
the time of the continuation failure it saw and counts the current failure as
a continuation only when it is that one, and a list whose last read failed
short of a continuation lends no placeholder rows. An edit's patch writes a
failed list's rows with `query.setState`, which keeps its failure.

## How it was found

Review of the previous fix's Team tab and person card changes, confirmed by
reading the query state transitions on a local stack.

## Prevention

`contacts.test.tsx` fails when a card mounting over a fresh cached lookup does
not read it again. `company-contacts.test.ts` fails when a list switched back
to shows its old rows while it is read again after another list's failed page,
when a new search starts from a failed list's rows, and when an edit's patch
clears a failed list's or a failed continuation's error.

## Prior art

- #591: made the reader follow open cards and kept a failed continuation's
  rows during a refetch; it left the gap while nothing holds the reader, and
  the flag it added carried across lists.
- #574: reads a record again when its view opens over a cached copy; the card
  now follows the same rule.
- #280: a page's failure state must come from the current key's own read,
  never a previous key's; the Team list had the same leak.
