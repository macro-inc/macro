---
pr: 2604
title: "fix(search): highlight correct term in sender name for contact searches"
date: 2026-04-15
area: "search"
crates: []
paths:
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(search): highlight correct term in sender name for contact searches

[#2604](https://github.com/macro-inc/macro/pull/2604), merged 2026-04-15.

## Symptom

Searching email by contact could highlight the wrong word in the sender name.

## Root cause

`getSearchData` in `queries/soup/transform-utils.ts` split the raw highlighted sender string on whitespace. This kept markup in one term and included unhighlighted words.

## Fix

Extract only marked terms with `extractSearchTerms` and lowercase them. The display can then highlight the term selected by the search backend.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2585](https://github.com/macro-inc/macro/pull/2585): Introduced the sender highlight regression identified in the PR body.
- [#1970](https://github.com/macro-inc/macro/pull/1970): Previously fixed sender-name highlighting for names derived from email addresses.
