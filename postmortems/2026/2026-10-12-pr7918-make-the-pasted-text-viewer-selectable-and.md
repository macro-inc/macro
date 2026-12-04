---
pr: 7918
title: "fix(paste): make the pasted text viewer selectable and copyable"
date: 2026-10-12
area: "paste"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/paste/PasteTextViewer.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(paste): make the pasted text viewer selectable and copyable

[#7918](https://github.com/macro-inc/macro/pull/7918), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Expanding a paste chip (or a "Replying to" referenced-text chip) opens the **Pasted text** / **Referenced text** viewer, but its text could not be highlighted or copied. Two independent causes, both fixed:

1. **Global `user-select: none`.** `index.css` defaults every element to `user-select: none` and opts back in only for inputs, `p *`, `.markdown-content *`, contenteditables, etc. The viewer's `<pre>` is portaled to `body`, outside all of those, so it was never selectable on any surface (composers, channel messages, documents). `PasteTextViewer` now adds `select-text`.
2. **Agent composers cancelled presses inside the viewer.** `AgentInput` and `ChatComposer` treat any `pointerdown`/`mousedown` outside the Lexical root as a padding tap and `preventDefault()` it to focus the editor. Solid routes delegated events from portal content back through the portal's component host, so presses in the viewer (dialog on desktop, drawer on mobile) reached that handler. A cancelled `pointerdown` means the browser never fires `mousedown`, so selection never started. Both handlers now ignore presses whose target isn't actually inside the composer's DOM.

Each fix alone is insufficient in the agent composers: with only `select-text`, the dialog's `pointerdown` is still `defaultPrevented` and nothing selects.

## How it was found

_not recorded_

## Prevention

- New regression tests in `AgentInput.test.tsx` and `ChatComposer.test.tsx`: the mocked editor portals a `<pre>` out of the composer like the paste viewer does. Presses on it must not be cancelled, and presses on the composer padding still are. Both tests failed before the fix.
- `bunx vitest run` on both composer suites plus `src/lib/core/component/LexicalMarkdown`: 70 files, 521 tests pass.
- `just check`: biome and ast-grep pass. Oxlint's complexity warning on `ChatComposer` predates this change (same score of 22 on the base file).
- Browser check on the local stack (headless Chrome via Playwright, real mouse drag in the dialog, reading `document.getSelection()`):
  - Agents new-conversation composer (`ChatComposer`): empty selection before, multi-line selection after.
  - `AgentInput` (agent UI gallery): empty selection before, multi-line selection after.
  - Channel composer and a sent channel message (static render): selection works after.
  - Clicking the Agents composer's padding still focuses its editor.
- A full `tsc` could not finish locally: with the local stack running, it exhausted the VM's 16 GB and thrashed. CI covers it.

Before (drag-select does nothing):

[Before: no selection in the Pasted text dialog](https://cursor.com/agents/bc-854b7a85-2995-4467-9fdb-cf2ef98fde82/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore-fix-agents-composer.png)

After (Agents composer):

[After: lines selected in the Pasted text dialog](https://cursor.com/agents/bc-854b7a85-2995-4467-9fdb-cf2ef98fde82/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-fix-agents-composer.png)

After (viewer opened from a sent channel message):

[After: selection in the viewer from a channel message](https://cursor.com/agents/bc-854b7a85-2995-4467-9fdb-cf2ef98fde82/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-fix-channel-message.png)

Also documents the selectable viewer in the AI chat app agent guide.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-854b7a85-2995-4467-9fdb-cf2ef98fde82?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-854b7a85-2995-4467-9fdb-cf2ef98fde82&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
