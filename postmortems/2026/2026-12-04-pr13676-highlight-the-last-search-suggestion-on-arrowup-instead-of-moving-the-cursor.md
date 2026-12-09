---
pr: 13676
title: "fix(email): highlight the last search suggestion on ArrowUp instead of moving the cursor"
date: 2026-12-04
area: "email"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/email-view/views/mobile/email-search.test.tsx"
  - "apps/web/src/features/email-view/views/mobile/email-search.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): highlight the last search suggestion on ArrowUp instead of moving the cursor

[#13676](https://github.com/macro-inc/macro/pull/13676), merged 2026-12-04.

## Symptom

In Mail's search field, with recent searches or views listed under it and none highlighted, ArrowUp moved the cursor to the start of the field. Rows are listed with none highlighted after every edit, so the first ArrowUp after typing did it, on desktop and on a phone with a hardware keyboard.

## Root cause

`moveInSuggestions` in `list-search-keys.ts` took ArrowUp only when a row was already highlighted (`active >= 0`). With none highlighted it returned false, `onKeyDown` did not prevent the key, and the browser moved the caret to the start of the input. The phone search page (`email-search.tsx`) had its own copy with the same guard. The guard came in with the hook's extraction in #10943 without a stated reason; #13310 made rows open with none highlighted, which made the path common.

## Fix

The desktop field and the phone page share one `moveSuggestionHighlight`. While rows are listed it always takes ArrowUp: with none highlighted it highlights the last row, otherwise it moves up, and from the first row back to none. It leaves arrows with a modifier to the field, which the phone page did not do before. ArrowDown is unchanged.

## How it was found

Found while fixing the same bug in Search's field (#13651). On dev Mail, typing `in:` listed 10 views; ArrowUp moved the caret from 3 to 0 and highlighted nothing.

## Prevention

`list-search.browser.e2e.ts` checks in Chromium that ArrowUp highlights the last recent search and leaves the caret where it was, then walks back to none. `email-search.test.tsx` checks that the phone page takes ArrowUp from the field to the last row and leaves Shift+ArrowUp to the field. Both tests fail without the change.

## Prior art

- [#13651](https://github.com/macro-inc/macro/pull/13651): the same fix in Search's field; this applies its rule to Mail's.
- [#10943](https://github.com/macro-inc/macro/pull/10943): extracted the list search keys and added the `active >= 0` guard on ArrowUp.
- [#13310](https://github.com/macro-inc/macro/pull/13310): rows open with none highlighted, which made the guarded path the common case.
- [#10949](https://github.com/macro-inc/macro/pull/10949): added the phone search page's own copy of the row keys.
- [#7579](https://github.com/macro-inc/macro/pull/7579): the option picker selects its last option on an initial ArrowUp, the same rule.
