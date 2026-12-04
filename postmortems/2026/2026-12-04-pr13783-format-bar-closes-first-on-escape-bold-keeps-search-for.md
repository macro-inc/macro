---
pr: 13783
title: "fix(command): format bar closes first on Escape; bold keeps Search for"
date: 2026-12-04
area: "command"
crates:
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/universal-input/browser-test/command-drafts.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/components/draft-editor.tsx"
  - "apps/web/src/features/universal-input/context/input-session.ts"
  - "apps/web/src/features/universal-input/primitives/follow-draft-edits.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.test.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.ts"
  - "apps/web/src/features/universal-input/universal-input.tsx"
  - "postmortems/2026/2026-12-04-pr13783-format-bar-closes-first-on-escape-bold-keeps-search-for.md"
severity: user-facing
source: written
---

# fix(command): format bar closes first on Escape; bold keeps Search for

[#13783](https://github.com/macro-inc/macro/pull/13783).

## Symptom

Two problems in Command K's composer:
- With text selected and the formatting bar open over the composer, one Escape closed both the bar and Command K. Everywhere else a layered surface closes one layer per Escape.
- Pressing Ctrl/Cmd+B on a typed request, such as "search messages from gabtest1 about budget", made **Search for** show the whole sentence for under a second. It then settled back to the extracted query.

## Root cause

- **Escape:** Command K's composer Escape is a hotkey that listens on the document in the capture phase, so it runs before the Lexical editor sees the key. It closed Command K and stopped the event, and the bar went away with the dialog. The editor's menus close on `KEY_ESCAPE_COMMAND`, which never ran.
- **Formatting:** the composer reports its Markdown, and any Markdown change counted as new text. `setText` bumped the draft's revision, reseeded the fields from the raw text, and queued classification and extraction again, so **Search for** showed the typed words until the new extraction arrived.

## Fix

- **Escape:**
  - The composer gives its host a `registerEscape` function on the input session. Command K's hotkey calls it before dismissing.
  - The function dispatches `KEY_ESCAPE_COMMAND` with the event. The menus (format bar, link menu, mention and skill search) take it at HIGH priority while open.
  - A LOW-priority listener in `DraftEditor` marks the event as unclaimed and stops it there, ahead of Lexical's rich-text Escape, which blurs the editor and also returns true.
  - Command K closes only on an unclaimed Escape.
- **Formatting:**
  - The draft editor reports `sameWords` when an edit kept both the plain text and the document's shape. The shape is the editor state with inline formatting left out.
  - Such an edit goes to the controller's `reformat`. For a search, `reformat` updates the Markdown without starting inference over. Other kinds take their body from the Markdown, so they start over as before.

## How it was found

Both were seen while verifying #13765 on dev, in the Command K composer as a test account.

## Prevention

Browser tests in `command-drafts.browser.e2e.ts`:
- The first Escape closes only the format bar, and the next closes Command K with the draft kept.
- Bolding a request keeps the extracted **Search for**. A later extraction is held for a minute, so a restart would show.
- An edit that changes the words extracts again.

The first two fail on main. A unit test checks that `reformat` keeps a search's inference and starts a note over; it fails without the search check.

Two mistakes came up while building the fix and are worth remembering:
- Treating "a `KEY_ESCAPE_COMMAND` handler returned true" as "a menu closed" is wrong. Lexical's rich-text plugin claims every Escape over a range selection at EDITOR priority, to blur the editor. A first version therefore kept Command K open on every Escape.
- A first version of the formatting fix also skipped inference for notes and messages, and their bodies lost the formatting. A review caught it.

## Prior art

- [#11657](https://github.com/macro-inc/macro/pull/11657): `MarkdownTextarea`'s `releaseEscape` lets a dialog close only on an Escape no editor menu claimed, using a LOW-priority marker. This fix follows that rule for a host whose Escape runs before the editor.
- [#2757](https://github.com/macro-inc/macro/pull/2757): an open inline menu must take Escape before a parent hotkey does.
- [#12591](https://github.com/macro-inc/macro/pull/12591): the open layer takes Escape ahead of Command K's hotkeys.
- [#13685](https://github.com/macro-inc/macro/pull/13685) and [#13765](https://github.com/macro-inc/macro/pull/13765): restored drafts and their formatting. #13765 also compares text rather than node identity, because formatting splits and merges text nodes.
- [#13360](https://github.com/macro-inc/macro/pull/13360): **Search for** reads the composer's text through `markdownToSearchText`, which is why a search's fields don't depend on formatting.
