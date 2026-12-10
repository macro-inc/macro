---
pr: 738
title: "fix(crm): show people you can see as people in Ask Macro lists"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/list-input.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/compile-graphql.test.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/compile-graphql.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/compile.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/types.ts"
  - "postmortems/2026/2026-12-10-pr738-show-people-you-can-see-as-people-in-ask-macro-lists.md"
severity: user-facing
source: written
---

# fix(crm): show people you can see as people in Ask Macro lists

[#738](https://github.com/macro-inc/macro-internal/pull/738).

## Symptom

An Ask Macro list that named CRM people showed every one of them as a muted
"Person · Can't be shown here" row, including people the viewer could open
from the CRM. Companies in the same list showed as normal rows.

## Root cause

The list widget resolves its fixed items through one Soup query filtered by
id, mapping each kind to a filter-store id field (`ID_FIELD_BY_TYPE`). The
filter store had id fields for companies and every other Soup kind, but for
CRM contacts only team, visibility and search fields, so people never entered
the query and every one of them fell through to the unavailable row. The
server, the GraphQL filter and the local cache index already read a contact
`id` literal; single-person reads such as a record's Activity and Pipelines
build it by hand.

## Fix

The filter store gains `crmContactId`, compiled to the contact filter's `id`
literal, and the list maps `crm_contact` refs to it, capped at one page (200)
of people per request so a long list stays under the server's filter size
limit. Visibility stays with the server's exact-id rule: members get only
people they can see, owners and admins also archived ones, as with companies.

## How it was found

Fixing the row's title in
[#720](https://github.com/macro-inc/macro-internal/pull/720), which named the kind "Person" but left every
person on that row.

## Prevention

`compile-graphql.test.ts` checks that `crmContactId` compiles to the contact
filter's `id` literal, alone and as an `Or` of several, and its generated
filter properties now cover the field. Both cases fail without the mapping.

## Prior art

- [#10765](https://github.com/macro-inc/macro/pull/10765)
  `postmortems/2026/2026-11-14-pr10765-show-databases-and-every-ref-an-items-list-names.md`:
  the same fallthrough for databases, because the list resolves refs only
  through Soup id filters; a kind without one shows unavailable.
- [#13793](https://github.com/macro-inc/macro/pull/13793)
  `postmortems/2026/2026-12-04-pr13793-show-channel-messages-in-item-lists-instead-of.md`:
  the same symptom for channel messages, fixed with a resolver outside Soup;
  people have a Soup id filter, so they take the Soup path like companies.
- [#14905](https://github.com/macro-inc/macro/pull/14905)
  `postmortems/2026/2026-12-08-pr14905-resolve-archived-companies-for-admins-on-exact-id-soup-reads.md`:
  an exact-id CRM read has its own visibility rule and bound; the contact read
  already applies the same members-versus-admins rule, and the list bounds the
  ids it sends.
- [#9505](https://github.com/macro-inc/macro/pull/9505)
  `postmortems/2026/2026-11-04-pr9505-add-admin-discovery-for-removed-people.md`:
  added the contact filter-store fields this one sits beside.
- [#5106](https://github.com/macro-inc/macro/pull/5106)
  `postmortems/2026/2026-07-23-pr5106-gate-optimistic-inserts-into-ai-list-widgets-by.md`:
  the list's insert gate mirrors its query; it still rejects contacts, which
  only affects inserted rows, and a fixed-items list takes none.
