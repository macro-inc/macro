---
pr: 12669
title: "fix(search): suggest the person a whole name names; tell channels apart"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/view-shell/trailing-name.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-suggestions.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.test.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/lib/i18n/locales/en/search-operators.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): suggest the person a whole name names; tell channels apart

[#12669](https://github.com/macro-inc/macro/pull/12669), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

The Search field read a typed name by its last word alone. "Pine Martin" offered a teammate named Martinez, the first person in the people source with a name word starting with "martin". A name with a digit in it ("gab test3") offered nobody, and `assignee:Pine Martin` treated "Martin" as a new plain word. Mail's search field had its own copy of the same logic and the same fault.

Smaller issues in the same list:

- An operator typed whole in capitals (`TYPE:DOC`, `priority:High`) kept the list open, offering its own lowercase form.
- Two channels or DMs with one name showed as two identical `in:#` rows.
- With `type:task` typed, `status:` still offered the call statuses.
- In the command menu's Search for, rows closed with Escape came back when the menu handed focus back to the field after its own keys moved it.

## Fix

**Names.** The new `components/view-shell/trailing-name.ts`, beside the other search-field text helpers, is shared by the Search field and Mail's field.

- A name typed at the end is up to three name words, digits allowed. Its last word needs three or more characters and a letter before people are looked up, and no name is read inside an open phrase quote.
- People are still looked up by the last word, so the people source's window stays as broad as before.
- Everyone named by the most trailing words is listed, whole names first, then in the source's own order. That order is unchanged: relationship first, as the @mention menu keeps it.
- Accents and apostrophes are folded on both sides, so `jose` still finds José.
- A picked row writes over the whole name, not just its last word.

**A person operator's value going on past a space.** After `assignee:`, `author:` or `from:`, the words that follow go on with the value while the combined words still start words of someone's name. So `assignee:Pine Martin` offers Pine. Once they don't, the word is a search word: `assignee:pine budget` searches "budget". A whole `me` never goes on. People are looked up by the operator's own value, and the continuation is checked against those results, so the lookup never depends on its own answer. Enter takes the first such row, as it does for any operator still being typed.

**Finished operators** are compared to the rows case-insensitively, so a whole `TYPE:DOC` closes the list.

**Channels of one name.** Channel values now carry the channel's id, plus a detail when another channel shares its name:

- for a DM or group, its other members by address;
- for a team channel, its team;
- otherwise, whether it is public or private.

In the Search view a pick binds the `in:#` token to that one channel through the bindings the view already keeps, the way a clicked tag is bound; a later pick for the same token replaces it. `SearchbarInput` takes this as a new optional `onBind` prop. In a field with `onBind`, such rows stay listed even when the name is typed whole, so there is something to choose.

**Statuses and priorities** follow the kinds the `type:` operators before them narrow the search to: `type:task status:` offers the task statuses, `type:call status:` the call statuses, and `type:call priority:` nothing. Each `type:` must hold, so the kinds are those every one names. This reads the operators with the existing `readSearchOperators` and doesn't change how they are read.

**Closed rows.** The field remembers why its rows closed. Rows closed with Escape stay closed when focus comes back. Rows the keyboard left, by an arrow past them or a Tab that moves on, come back with focus, as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts`
- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-values.test.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx`

## Prior art

_not recorded_
