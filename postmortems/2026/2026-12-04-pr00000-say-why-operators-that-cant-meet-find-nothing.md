---
pr: 00000
title: "fix(search): say why typed operators that can't meet find nothing"
date: 2026-12-04
area: "search"
crates:
  - "search_service"
  - "web"
  - "docs"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/search-starters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-empty-reading.ts"
  - "apps/web/src/features/universal-input/core/search.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): say why typed operators that can't meet find nothing

[#00000](https://github.com/macro-inc/macro/pull/00000).

## Symptom

Search found nothing, or searched the wrong text, without saying why:

- `type:task from:me` searched tasks for the text "from:me", and `type:calendar
  in:launch` searched events for "in:launch". The field didn't mark the
  `from:` or `in:`, and the empty state gave the generic hint.
- `status:open OR status:missed from:me author:me` found nothing and said a
  search by sender needs a word, though every two of its operators share a
  kind of item.
- `from:pine assignee:me` said no person is named "pine", and `in:#launch
  assignee:me` offered the closest channel, though no name could make those
  operators meet.

## Root cause

[#13564](https://github.com/macro-inc/macro/pull/13564) let `from:` and `in:`
read where the other operators leave none of their kinds, but only with no
`type:`. With one, they fell back to words, so the search looked for their
text. The web's reading of operators apart compared them two at a time, so
three that only fail together had no message. And the empty state checked a
name that names nothing before operators apart, so it asked the directory and
offered a fix that couldn't help.

## Fix

`from:` and `in:` read beside a `type:` that leaves none of their kinds, as
they do beside other operators, as long as no email is left for Mail's
operators: `type:email from:me` stays Mail's. The web reads the same way, and
when no two operators are apart it names the first one that leaves the others
none beside only the ones before it that leave it none. While operators are
apart, neither the empty state nor the field's lookup asks a person's name,
the empty state names no missing channel, tag or person, and Search for in
`Cmd+K` takes them without asking for a word.

## How it was found

Code reading while fixing [#13564](https://github.com/macro-inc/macro/pull/13564),
then reproduced on dev.

## Prevention

The shared rows in `typed_operators.json` pin both readers: `type:task
from:me`, `type:task -from:me launch`, `type:calendar in:launch`, `type:doc
in:#launch` and two operators three ways apart now read every operator and
leave no kind. `searchOperatorsApart` tests cover a type and a triple, and the
empty-state tests check that no name is asked or called missing beside
operators apart; the person-name and `Cmd+K` tests check the field's lookup
and Search for beside them. Each fails on the code before this change.

## Prior art

- [#13564](https://github.com/macro-inc/macro/pull/13564): the same fallback to
  words without a type; this extends it to a type and adds the triple.
- [#12578](https://github.com/macro-inc/macro/pull/12578): `from:` and `in:`
  became text once the filters left out the kind that reads them; the same
  shape.
- [#13316](https://github.com/macro-inc/macro/pull/13316): a minus person
  operator fell back to a word; `-from:` beside a type is covered here too.
- [#13090](https://github.com/macro-inc/macro/pull/13090): the desktop and phone
  empty states share `createSearchEmptyReading`, so the order of reasons is set
  there once.
