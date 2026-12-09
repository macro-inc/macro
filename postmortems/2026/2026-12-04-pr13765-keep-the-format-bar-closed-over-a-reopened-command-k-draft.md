---
pr: 13765
title: "fix(command): keep the format bar closed over a reopened Command K draft"
date: 2026-12-04
area: "command"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/universal-input/browser-test/command-drafts.browser.e2e.ts"
  - "apps/web/src/features/universal-input/components/draft-editor.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/popup/popupPlugin.ts"
  - "postmortems/2026/2026-12-04-pr13765-keep-the-format-bar-closed-over-a-reopened-command-k-draft.md"
severity: user-facing
source: written
---

# fix(command): keep the format bar closed over a reopened Command K draft

[#13765](https://github.com/macro-inc/macro/pull/13765), merged 2026-12-04.

## Symptom

A Command K draft reopened in the composer came back with its text selected, and the composer's floating format bar (bold, italic, link, Body) sat over the top of the Search card until the person typed or clicked.

## Root cause

[#13685](https://github.com/macro-inc/macro/pull/13685) made the reopened draft come back selected, so typing replaces it. `DraftEditor` sets that selection from code, and `popupPlugin` opens the format bar for every non-empty range a `SELECTION_CHANGE_COMMAND` reports, with no way to tell a selection made by code from one the person made. Lexical reads the code's selection back from the DOM and reports it like any other.

## Fix

`popupPlugin` takes `SELECTION_FROM_CODE_COMMAND`, which `DraftEditor` sends before restoring the selection. The popup stays closed while that selection stands. After the person's first key or pointer press in the editor, a different selection, or a select-all, opens it as before. Editors that never send the command are unchanged.

## How it was found

A dev walk of #13685's Command K change: the restored composer showed the format bar with nothing selected by the person.

## Prevention

`command-drafts.browser.e2e.ts` checks the bar stays closed after a restore and opens for Shift+arrow, select-all and a double-click, each from a fresh restore, and stays closed after Ctrl/Cmd+B on the restored text, including a draft of plain and bold text that bolding merges into one text node. A first version that ended the hold on any key press failed the Ctrl/Cmd+B case, and one that compared Lexical's node keys failed the merge.

## Prior art

None found for the popup's opening rule. [#11407](https://github.com/macro-inc/macro/pull/11407) (a stale selection written back over the browser's on click) and [#9028](https://github.com/macro-inc/macro/pull/9028) (format menu position) touched nearby code. Neither changed when the popup opens.
