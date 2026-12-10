---
pr: 720
title: "fix(crm): name CRM records Company, Person and Pipeline in Ask Macro lists"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "postmortems/2026/2026-12-10-pr720-name-crm-records-company-person-and-pipeline-in-ask-macro-lists.md"
severity: user-facing
source: written
---

# fix(crm): name CRM records Company, Person and Pipeline in Ask Macro lists

[#720](https://github.com/macro-inc/macro-internal/pull/720).

## Symptom

An Ask Macro list that named a CRM company the viewer could not see, such as
an archived company for a member, showed a "Can't be shown here" row titled
"Crm company". People and pipelines read "Crm contact" and "Crm pipeline".

## Root cause

The list widget titles an item it cannot show by its entity type, with
underscores turned into spaces and the first letter capitalised. That reads
well for `static_file` or `email`, but the CRM types carry a `crm_` prefix and
the CRM calls a contact a person, so their internal names reached the screen.

## Fix

`kindLabel` in `widgets/List.tsx` looks CRM kinds up first and names them as
the CRM does: Company, Person and Pipeline. Every other kind keeps the
capitalised type.

## How it was found

A dev walk of the CRM rollout, signed in as a team member, asking Ask Macro for
a list of companies.

## Prevention

No test is added: no browser fixture renders the list widget without the
GraphQL cache engine, and the web testing rule keeps copy out of unit tests.
New CRM entity types should get a reader's name in `KIND_LABEL_BY_TYPE` when
they are added to `EntityRef`.

## Prior art

- [#13767](https://github.com/macro-inc/macro/pull/13767)
  `postmortems/2026/2026-12-04-pr13767-name-the-crm-person-or-company-a-change-was-on.md`:
  a surface that listed only the older entity types read CRM records wrongly;
  CRM types need handling wherever an entity type reaches the screen.
- [#9390](https://github.com/macro-inc/macro/pull/9390)
  `postmortems/2026/2026-11-02-pr9390-separate-crm-records-from-people.md`:
  a CRM contact is a person record, not a user, and is named as the CRM names it.
- [#14918](https://github.com/macro-inc/macro/pull/14918)
  `postmortems/2026/2026-12-08-pr14918-render-entity-chips-and-offer-inline-contact-mentions.md`:
  CRM references rendered as raw identifiers until the shared renderer learned
  their kind.
