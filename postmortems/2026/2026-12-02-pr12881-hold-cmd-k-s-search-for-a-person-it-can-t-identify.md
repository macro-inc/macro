---
pr: 12881
title: "fix(search): hold Cmd+K's search for a person it can't identify"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/core/input.ts"
  - "apps/web/src/features/universal-input/core/recipient-references.test.ts"
  - "apps/web/src/features/universal-input/core/search.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "apps/web/src/features/universal-input/queries/extracted-search.test.ts"
  - "apps/web/src/features/universal-input/views/search-draft.tsx"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): hold Cmd+K's search for a person it can't identify

[#12881](https://github.com/macro-inc/macro/pull/12881), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The rule now depends on who wrote the name:

- **A person the model extracted holds the search**, as before the earlier change:
  - a name in its structured filters, until the directory matches exactly one (`resolveSearchFilters`);
  - a name it wrote as an operator in its words, such as `from:Pat`, always (`searchDraftText`; see below).
- **A name a person types after an operator in Search for searches by name**, as Search's own field does. Only an address still being typed (`assignee:pat@`) holds it (`unresolvedSearchPeople`).
- **A held person stays held through edits.** An edit makes the field's text the whole search, which would turn the model's held name into a typed one as soon as any word was added beside it. The draft names the operators it holds (`SearchDraftText.held`, such as `from:Pat`). Each edit stores the ones its text still has, word for word (`searchHeld`, `searchHeldIn`), and they keep holding until the person changes or removes them.

`searchPeopleNamed` reads the names after `from:`, `assignee:` and `author:`, other than `me` and whole addresses. Both paths use it. `from:` counts as a sender the way the reader decides it: whenever the other operators leave channels or calls to search, with or without a `type:`. A `type:` that names email keeps it Mail's. Before this, a `from:Pat` the model wrote into an untyped search was never held, though the search reads it as a sender and resolves the name to everyone it names.

A person the model writes as an operator into its words holds whatever the directory says, because no people lookup asks about those names. That was the behaviour before the earlier change, and it can't widen a search. Matching those names would mean rewriting the model's words.

## How it was found

_not recorded_

## Prevention

- Unit tests cover:
  - an assignee and an author matched to no one and to several;
  - a uniquely matched assignee, written as their address;
  - a sender in the model's words, with and without a `type:`;
  - a word added beside held people, changing one of them, and an address in its place;
  - an edited field searching by name;
  - an untyped half-typed address.
- The tests the earlier change flipped expect the hold again: in `search.test.ts`, `recipient-references.test.ts` and `extracted-search.test.ts`.
- The browser test for an extracted sender expects:
  - the hold;
  - the hold again after a word is typed beside it;
  - a different typed name searching;
  - a half-typed address holding.
- Against main's `search.ts`, 5 unit tests and that browser test fail. Against this PR's first commit, which released the hold on any edit, 4 unit tests and the browser test fail.

## Prior art

_not recorded_
