---
pr: 402
title: "fix(recipients): rank thread addresses below people you work with"
date: 2026-12-09
area: "recipients"
crates:
  - "web"
paths:
  - "apps/web/src/features/onboarding/queries/team-contacts.ts"
  - "apps/web/src/lib/core/component/recipient-options.ts"
  - "apps/web/src/lib/core/component/recipient-search.test.ts"
  - "apps/web/src/lib/core/component/recipient-search.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "apps/web/src/lib/queries/contacts/window-size.ts"
  - "postmortems/2026/2026-12-09-pr402-rank-thread-addresses-below-people-you-work-with.md"
severity: user-facing
source: written
---

# fix(recipients): rank thread addresses below people you work with

[#402](https://github.com/macro-inc/macro-internal/pull/402).

## Symptom

In Forward, typing the first letters of a colleague's name listed an address from the thread, one rarely emailed, as the first suggestion and highlighted it, above people emailed often. A new message ranked the same text correctly, because it lists no thread addresses.

## Root cause

Reply and forward pickers pass the thread's addresses as scoped options beside the directory's personal window, which the relationship ranking (#250) already orders. `suggestRecipients` ranked both with the local name search, which scores brevity and recency and knows nothing of relationships. `preserveOrderedWindow` then kept every non-window row in the slot that search gave it. A short, nameless thread address won that search, so it kept the first slot.

## Fix

Each person only a scoped source lists, including addresses added to the thread by hand, now follows the people on the window's first page who match the text at least as well. An address typed in full still leads, and the address being typed, groups and agents keep their slots. Only the first page counts, so pages loaded while scrolling list below the thread address instead of pushing it further down.

## How it was found

A dev walk of #250 on test accounts: Forward put a thread address above a frequent correspondent while a few letters of their name were typed, and a new message did not.

## Prevention

`recipient-search.test.ts` covers:
- the window's people before a thread address for the empty field and partial text;
- an address added by hand;
- a thread address staying above a later page of the window;
- a thread address typed in full still leading.

The first three fail on the previous ranking.

## Prior art

- [#250](https://github.com/macro-inc/macro-internal/pull/250) `postmortems/2026/2026-12-08-pr250-rank-composer-recipients-by-frecency-and-local-part.md`: the relationship bands this merge bypassed for scoped options.
- [#11046](https://github.com/macro-inc/macro/pull/11046) `postmortems/2026/2026-11-17-pr11046-rank-matching-names-before-recent-people.md`: scoped people ranked by recency over better matches; moved onto shared tiers with recency as the tiebreak.
- [#10285](https://github.com/macro-inc/macro/pull/10285) `postmortems/2026/2026-11-11-pr10285-keep-menu-selection-ordering-and-paging-stable.md`: a source preference must not displace better matches, and window order must stay stable across pages.
- [#7198](https://github.com/macro-inc/macro/pull/7198) `postmortems/2026/2026-09-29-pr7198-stabilize-people-and-document-results-while-typing.md`: mixing locally ordered rows into ranked people lost the interaction ranking.
