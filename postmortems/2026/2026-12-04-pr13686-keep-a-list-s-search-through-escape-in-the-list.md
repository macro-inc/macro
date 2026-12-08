---
pr: 13686
title: "fix(search): keep a list's search through Escape in the list"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/list/use-list-interactions.ts"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/list-search-escape.ts"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-list.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/primitives/create-email-mobile-search.test.ts"
  - "apps/web/src/features/email-view/primitives/create-email-mobile-search.ts"
  - "apps/web/src/features/email-view/use-email-list-hotkeys.ts"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.ts"
  - "apps/web/src/features/email-view/views/mobile/email-search.test.tsx"
  - "apps/web/src/features/email-view/views/mobile/email-search.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/list.ts"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/list-search.spec.ts"
  - "apps/web/tests/email-e2e/ways-list1-header.spec.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-04-pr13686-keep-a-list-s-search-through-escape-in-the-list.md"
severity: user-facing
source: written
---

# fix(search): keep a list's search through Escape in the list

[#13686](https://github.com/macro-inc/macro/pull/13686), merged 2026-12-04.

## Symptom

In Mail, Tasks, Drive and every other list with a header search, pressing Escape twice quickly, once to leave the field and once more, cleared the search. On a phone, Android Back on Mail's search page ended the search.

## Root cause

#10894 made Escape leave a list's search field with the search kept. The same change gave Escape in the list a next step: clear the search (`registerListSearch` and the split's `Clear search` hotkey, which the unified list's split Escape also called). Escape is the key people press to step out, so a quick second press landed in the list and cleared the search. On the phone, Back and Escape called the page's Cancel, which ends the search.

## Fix

No Escape clears a list search. The shared keys no longer register the clearing step, its registry is deleted, the unified list's split Escape goes back to clearing a selection and closing a spotlight, and Drive's redesigned list stops clearing its search on its own Escape. The field's X ends a search. Mail's narrow field, which stays open when left empty, closes on Escape in the list only while nothing is typed in it. On a phone, Back and Escape leave Mail's search page and keep what was typed for the next opening, which shows it selected. Cancel still ends it, and a tab change after Back keeps it.

## How it was found

Mapped while checking what Escape does in every search field for the Search view's own Escape bug (#13667).

## Prevention

`list-search.browser.e2e.ts` presses Escape in the field, then repeatedly in the list, in a list header and in a sidebar, and requires the search and its rows to stay until the field's button ends them. The wide Mail-style header keeps its field through Escape in the list. `create-email-mobile-search.test.ts` and `email-search.test.tsx` cover Back keeping the search, through a tab change too, the selected restore, and Cancel ending it. `use-email-view-hotkeys.test.tsx` keeps a typed search through Escape and closes an empty field. The email end-to-end specs press Escape in the list and expect the search kept. These tests fail against the old code.

## Prior art

- [#10894](https://github.com/macro-inc/macro/pull/10894), `postmortems/2026/2026-11-16-pr10894-move-from-list-search-fields-into-the-results-and.md`: made Escape in the field keep the search and added the list's clearing step that this PR removes.
- [#13667](https://github.com/macro-inc/macro/pull/13667), `postmortems/2026/2026-12-04-pr13667-keep-what-you-typed-when-escape-leaves-the-field.md`: the same root cause in the Search view.
- [#12116](https://github.com/macro-inc/macro/pull/12116), `postmortems/2026/2026-11-25-pr12116-remember-settled-mail-searches-without-breaking.md`: the field's teardown reports its state in a microtask. Back now leaves through the same close, so that path is unchanged.
- [#8750](https://github.com/macro-inc/macro/pull/8750), `postmortems/2026/2026-10-24-pr8750-close-the-phone-menu-on-one-escape-or-android-back.md`: Escape and Android Back do the same thing on a phone, and they still do.
- [#8279](https://github.com/macro-inc/macro/pull/8279), `postmortems/2026/2026-10-19-pr8279-restore-mobile-results-on-back-navigation.md`: phone Search keeps its query across Back. Mail's search page now does too.

Pattern: an Escape step that discards what was typed, added beside the step that leaves the field.
