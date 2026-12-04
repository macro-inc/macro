---
pr: 11407
title: "fix(channels): keep the caret where a click in the composer puts it"
date: 2026-11-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/caret.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep the caret where a click in the composer puts it

[#11407](https://github.com/macro-inc/macro/pull/11407), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

With a draft already typed in a channel composer, a click elsewhere in the text
sometimes left the caret where it was. The click was lost, not slow. Macro task:
https://macro.com/app/task/01a1f0d1-98a6-71f2-84bf-4ba296ed4381

Every desktop click inside `MarkdownShell` called `editor.focus()`. In Lexical
that writes the editor's *stored* selection back to the page. The browser moves
the caret on mousedown, but Lexical only stores the new caret when the
`selectionchange` task runs. When the click event runs before that task, the
stored selection is still the old caret, and `focus()` puts it back. That
happens when press and release arrive together (a trackpad tap-to-click), or
when the main thread is busy at the click (an autosave, a typing indicator, a
list render).

Measured on the production `ChannelInput` fixture with a 3-line draft. Each
cell is 96 clicks: 8 positions (start, mid-word, other lines, line ends); no
typing beforehand, or 0, 300 and 2000 ms after the last keystroke; typed,
remounted and reloaded drafts.

| Runtime | Press held | Caret moved, before | After |
| --- | --- | --- | --- |
| Chrome 151 | 0 ms | 7/96 | 96/96 |
| Chrome 151 | 80 ms | 96/96 | 96/96 |
| Desktop app (CEF 151) | 0 ms | 10/96 | 96/96 |
| Desktop app (CEF 151) | 80 ms | 95/96 | 96/96 |

With an 80 ms click and a 100 ms task queued at mousedown, 0/4 clicks moved the
caret before the fix and 4/4 after.

## Fix

- `MarkdownShell`: re-focus the editor on click only when focus isn't already
  inside it. A click in the text has already focused the editor and placed the
  caret, and `restoreFocusPlugin` already leaves click focus to the browser. A
  click outside the editable root still focuses the editor, as before.
- `caret.browser.e2e.ts` (channel composer browser suite) taps into a typed
  draft and a restored one, sending press and release together, then types at
  the tapped spot. It also checks that a click just outside the text still
  focuses the composer. Without the fix, both tap tests fail on every run.
- Docs: the suite README, `apps/web/AGENTS.md`, the channels agent guide, and a
  `desktop-cef/AGENTS.md` recipe for running a local desktop build against a
  Vite server and driving it over CDP.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/caret.browser.e2e.ts`

## Prior art

_not recorded_
