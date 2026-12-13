---
pr: 1379
title: "fix(crm): show the company, keep rows still and follow the keys in Merge with…"
date: 2026-12-13
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/core/merge.test.ts"
  - "apps/web/src/features/crm/core/merge.ts"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-13-pr1379-show-the-company-keep-rows-still-and-follow-the-keys-in-merge-with.md"
severity: user-facing
source: written
---

# fix(crm): show the company, keep rows still and follow the keys in Merge with…

[#1379](https://github.com/macro-inc/macro-internal/pull/1379).

## Symptom

In **Merge with…** for a person, someone who shares one of their addresses but
has another of their own showed both addresses and no company, so two people of
the same name couldn't be told apart. On a slow load the people who share an
address appeared at the top after the rest of the list, pushing the row under
the pointer down. The arrow keys did nothing from the search, Enter didn't tick
a row, and Escape closed the whole dialog from any step.

## Root cause

The row's detail line joined every identifier, then the company, in one line
cut off with an ellipsis; a same-address person carries their primary address
and the shared ones, which filled the line before the company. The picker's
source lists the same-address lookup ahead of Quick Access, and the list
rendered whatever the sources held at each moment, so a lookup answering
second inserted rows above the ones on screen. The rows were Kobalte
checkboxes, each its own Tab stop, with no key handling on the search, and the
dialog used Kobalte's default Escape, which closes.

## Fix

A person's row shows one address, the shared one first, then their company,
and the line wraps instead of cutting off; a search still matches every
address. The list waits up to 1.5 s for the same-address lookup behind a
loading skeleton, and from then on rows already shown keep their places for
the same search: later answers go below. Outside a phone sheet the search is a
combobox over a listbox, as in the entity pickers: arrows (and Ctrl+J/K) move
the highlight with wrap, Enter ticks it, pointer moves follow it, the
highlight stays on its record when rows above it leave, and the list keeps
focus in the search. Escape goes back a step like Back and closes only
from the first step; a confirm running online still holds the dialog. Phone
sheets keep tappable checkboxes. Companies share the component and get the
same keys and steady rows.

## How it was found

A dev walk of the people merge after the same-address lookup shipped, on
desktop and at phone width.

## Prevention

Unit tests for the row detail, the shared-address order and the steady list
order. Dialog tests that fail on the old dialog: the row shows the shared
address then the company and a search still finds the other address; a late
same-address answer is listed first when it comes within the wait and below the
shown rows after it; arrows and Enter from the search; Escape steps back from
review to the list and closes only there.

## Prior art

- #13323 tells same-named records apart by primary address, then company; the
  row keeps that order with one address.
- #13639 wrapped a detail line instead of truncating it so the deciding field
  stays visible at phone width.
- #13278, #12772 and #12743 set per-step focus in the merge dialog; Escape now
  lands on the same controls Back does.
- #542 and #562: one Escape closes one layer (the CRM `DialogEscape`), the
  rule the step-back follows; #13783 kept it for nested pickers.
- #12047 guarded Enter on a default highlight; the highlight here starts on the
  first row and resets with each search.
- #7579 and #13676 (`list-search-keys.ts`) and #13751, #609: arrow keys from a
  search into its list, the pattern followed with wrap.
- None found for rows reordering when a later source answers; the entity
  pickers' rule that Enter's row never shifts under the user is the precedent.
