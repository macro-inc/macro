---
pr: 13334
title: "fix(editor): type and delete around @mentions on Android keyboards"
date: 2026-12-03
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/people-ranking.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/actionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/emojis/emojisPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/mentions/mentionsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/skills/skillsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/snippets/snippetsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tags/tagsPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/shared/registerInlineMenuTrigger.ts"
severity: user-facing
source: backfilled
---

# fix(editor): type and delete around @mentions on Android keyboards

[#13334](https://github.com/macro-inc/macro/pull/13334), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-7448. On Android, typing around an @mention in a composer went wrong in several ways, reproduced on an Android emulator with real key taps against the production channel composer:

- **The typed name stayed beside the chosen mention.** Android keyboards commit `@` with no keydown naming the symbol, so the `@` menu opened from `beforeinput`, whose target range the browser had already fixed at the old caret. Lexical put the `@` and the caret there, before the new search: the name went into the text, the menu never filtered, and `Hi a teammate` stayed beside the mention.
- **Text typed after a mention was duplicated** (`@AlinaAlinaok`). The browser gives the keyboard the editor's text, chip labels included. A keyboard that composes words (Gboard on phones, AOSP keyboards) takes a caret touching `@Alina` for the end of a word and recomposes the label with the next key. The chip can't be edited, so the composed word lands beside it, on every key.
- **The first letter after a mention was lost.** The keyboard is still composing the search term when a person is picked; removing the search moved Lexical's composition to the paragraph, so the next word joined a composition already under way.
- **Deleting beside a chip did nothing and the caret vanished.** AOSP keyboards delete with `deleteSurroundingText`, a `beforeinput` whose target range is inside the chip; keyboards also move the caret by text offsets (Gboard's space bar) that can land inside it. Lexical has no selection there, so it dropped the caret.

The emulator's Gboard commits each key and deletes with Backspace keys, so it never composes; the composing cases were reproduced with an AOSP-based keyboard (HeliBoard) on the same emulator. Desktop keyboards were not affected.

## Fix

- `registerInlineMenuTrigger`: `onTrigger` returns whether it opened a search; when it did from `beforeinput`, a `BEFORE_INPUT_COMMAND` handler above Lexical's prevents the event, since the search already holds the symbol and the caret. Applies to `@ : / ; #`.
- `$removeInlineSearch` (`packages/lexical-core`) ends a composition with the search node.
- `DecoratorRenderer` puts a zero-size image on each side of inline decorators in editable editors. The browser reads an image to the keyboard as a non-letter, so a caret beside a chip touches no word. A text separator did the same but gave the browser a caret position inside the chip (Enter beside a chip then hid the keyboard); CSS can't hide a label from the keyboard. The image hides beside decorators that render a block (booking link cards), where it would add an empty line.
- `inlineDecoratorKeyboardPlugin` (registered with rich text): deletes the whole inline decorator when a keyboard's deletion falls within it, and moves a collapsed caret that lands inside one to its side before Lexical reads it.
- Tests: `mentionTrigger.test.ts` (composition ends with the search); `people-ranking.browser.e2e.ts` replays the emulator's event sequences in Chromium with an Android user agent: software-keyboard `@`, composing after a mention, the word breaks beside a chip, and a caret and a `deleteSurroundingText` deletion inside a chip's label. The channel test fixture now renders the app's mention chips (`initializeLexical()`).
- `docs/agent-guide/channels.md`: the Android check now covers typing and deleting after a mention, with a composing keyboard.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/people-ranking.browser.e2e.ts`

## Prior art

_not recorded_
