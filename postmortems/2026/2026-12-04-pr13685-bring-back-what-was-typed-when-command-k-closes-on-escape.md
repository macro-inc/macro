---
pr: 13685
title: "fix(command): bring back what was typed when Command K closes on Escape"
date: 2026-12-04
area: "command"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/state.test.ts"
  - "apps/web/src/features/command/state.ts"
  - "apps/web/src/features/universal-input/browser-test/command-drafts.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/command-input.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/components/draft-editor.tsx"
  - "apps/web/src/features/universal-input/context/input-session.ts"
  - "apps/web/src/features/universal-input/primitives/follow-draft-edits.ts"
  - "apps/web/src/features/universal-input/universal-input.tsx"
  - "docs/agent-guide/navigation.md"
  - "postmortems/2026/2026-12-04-pr13685-bring-back-what-was-typed-when-command-k-closes-on-escape.md"
severity: user-facing
source: written
---

# fix(command): bring back what was typed when Command K closes on Escape

[#13685](https://github.com/macro-inc/macro/pull/13685), merged 2026-12-04.

## Symptom

In Command K, pressing Escape twice quickly, once to close the suggestions and once more, closed the menu and lost the typed search, including an edited Search for. A click outside or Cmd+K again lost it too.

## Root cause

Every close went through the same path. `onMenuClose` emptied the query, the composer unmounted with its draft, and each opening started empty. Nothing told closing without acting (Escape, a click outside) apart from closing after acting on the draft. So Escape, which closes the rows first and the menu second, discarded the draft on its second press.

## Fix

`dismiss` keeps the typed text and the composer's draft. `close`, used after acting, uses them up. The menu decides as it opens whether to show the kept draft: only an opening of its own (All, no command scope, no entity actions) does, with the text selected so typing replaces it. A composer draft starts afresh when its first edit replaces all of its selected text, which the editor reports from its selection before the edit, and only the first composer of an opening takes the kept draft. Closing while the composer sends keeps nothing. Because the draft now comes back selected, an input method's first keystroke on Firefox or Safari starts a composition over a full selection, which Lexical replaces with a no-break space. The composer reports that it is composing, Command K keeps it open until the composition ends while its search follows the composer, and the editor keeps its document while composing; this rests on Lexical's source, not a real IME. The composer also reports a composition's end when the text stays the same, and the draft skips text it already has, so that report starts no new prediction.

## How it was found

Mapped while checking what Escape does in every search field for the Search view's own Escape bug (#13667).

## Prevention

`state.test.ts` follows a kept draft through dismissals, openings for a category or for entity actions that act on a row, the open effect running again mid-opening, a draft emptied by hand, and a close while sending. `command-drafts.browser.e2e.ts` reopens the real menu: a search comes back selected and typing replaces it, an edited Search for comes back after Escape closed its suggestions and then the menu, typing or pasting over a restored draft reads it afresh, however alike the new text, while an edit that leaves the rest of the text, or only formats it, keeps its fields, a restored composer cleared and given the same text again opens afresh, a composition starting over the restored text under a Firefox user agent keeps the composer open, one ending with nothing typed closes it, and closing Command K during one keeps none of the replaced text, and a search that was acted on is gone. `composer.browser.e2e.ts` commits a real Chromium composition over CDP and checks that it asks for no extra prediction. The new tests fail against the old menu. Independent reviews of the earlier versions found four ways the draft could be lost or come back stale, and two flaws in the input method handling (a stale search after closing mid-composition, an extra prediction on commit); each one has a test.

## Prior art

- [#13667](https://github.com/macro-inc/macro/pull/13667), `postmortems/2026/2026-12-04-pr13667-keep-what-you-typed-when-escape-leaves-the-field.md`: the same root cause in the Search view. Escape had a step that discarded what was typed, and the fix there too makes Escape only close or leave.
- [#12668](https://github.com/macro-inc/macro/pull/12668), `postmortems/2026/2026-12-01-pr12668-keep-cmd-k-on-search-for-unless-a-row-matches.md`: each opening resets to All. A restored draft does not bring back the previous category.
- [#13119](https://github.com/macro-inc/macro/pull/13119), `postmortems/2026/2026-12-02-pr13119-keep-typing-in-cmd-k-s-field-after-a-category.md`: focus stays in the field. A restored draft comes back focused.
- [#12160](https://github.com/macro-inc/macro/pull/12160), `postmortems/2026/2026-11-25-pr12160-keep-typing-in-cmd-k-s-search-for-field-in-place.md`: Search for must not remount while edited. The restored draft mounts once with its fields.
- [#12487](https://github.com/macro-inc/macro/pull/12487), `postmortems/2026/2026-11-30-pr12487-submit-an-edited-search-for-at-once.md`: an edited Search for is ready at once. The restored draft keeps its edited fields, so it is ready without waiting for extraction.

Pattern: a key that both dismisses and discards. When closing without acting and closing after acting share one path, the user's input goes with every close.
