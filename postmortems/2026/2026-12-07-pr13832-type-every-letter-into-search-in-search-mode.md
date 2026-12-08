---
pr: 13832
title: "fix(create-menu): type every letter into search in Search mode"
date: 2026-12-07
area: "create-menu"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/canvas.mdx"
  - "apps/docs/product/channels.mdx"
  - "apps/docs/product/drive.mdx"
  - "apps/docs/switch-to-macro.mdx"
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/features/command/Launcher.chord.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/create-menu-commands.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(create-menu): type every letter into search in Search mode

[#13832](https://github.com/macro-inc/macro/pull/13832), merged 2026-12-07.

## Symptom

With the create menu open and Search mode on, pressing D created a new document right away instead of typing `d` into the search field. This happened even when the field was empty and the menu had been open for several seconds. Search mode exists so that typed letters search the create options.

## Root cause

#13060 let the first key after the **C** shortcut run its item's create shortcut even in Search mode. `openCreateMenuFromShortcut` set a pending-chord signal, `itemHotkeysActive` allowed item hotkeys while it was set, and only the next non-modifier key cleared it. There was no time limit, so a D pressed long after the menu opened still finished the chord. This contradicted what Search mode is for, and it reached people who never meant to use the chord.

A second path predates #13060. The `c` shortcut also activates a create command scope, where `GlobalHotkeys` registered every create item with no Search-mode check. On the first open after a page load, the launcher layout is still loading, so that scope stays active for a moment. A letter pressed then ran its item: on the PR preview, a C then D sent within a few milliseconds created a document with Search mode on.

## Fix

The product decision is that item shortcuts never run in Search mode. The fix removes the pending-chord state, its keydown listener, the separate opener and the auto-repeat guards. Item hotkeys again run only when `!searchMode()`, with each item's own `runWithInputFocused`, and the global **C** toggles the menu as before. The command-scope registrations moved into `create-menu-commands.ts`, beside a hotkey interceptor. While the desktop create menu is open in Search mode and its layout has not mounted, the interceptor swallows dispatched keydowns and keyups except Escape and Ctrl/Meta/Alt combinations. Releases that leave no keys held bypass both interceptors and command lookup, so those releases are not swallowed. Disabling the items alone was not enough. An unclaimed key walks up to the view the menu opened over, where `e` marks the focused item done. Once the dialog focuses itself, keys reach the global scope, where `g` starts go-to. And releasing C while the letter is still held hands the active scope back to the view. So the interceptor keys on the layout not having mounted, not on the active scope. People who want **C then letter** turn Search mode off, where it works unchanged.

## How it was found

A screen recording of the desktop app on production showed it: the menu was open with Search mode on, and D created a document. Reading the launcher code led to the pending chord from #13060. A keyboard walk on the PR preview over CDP found the cold-open path.

## Prevention

`Launcher.chord.test.tsx` now asserts the rule. In Search mode, C then E types `e` and C then Shift+E types `E`, and neither runs the item. Before the launcher has mounted, C then E, a C-to-E rollover, and E or G after the dialog has focused itself run neither the item, the page's own `e` nor the global `g`. With Search mode off, C then E creates, both before and after the launcher mounts. The two Search-mode tests fail when the menu is opened the way #13060's shortcut opened it, and the before-mount test fails without protection (the item runs), with only the items disabled (the page's `e` runs), and with a guard on the active scope that ignores releases (the rollover reaches the page's `e`, and after the dialog focuses `g` runs). The agent guide now states the rule. Customer docs and agent-guide recipes no longer present C then a letter as the default route.

## Prior art

- [#13060](https://github.com/macro-inc/macro/pull/13060): added the exception this reverses. It fixed a C-then-letter report by widening when item hotkeys may run while the search field has focus.
- [#5601](https://github.com/macro-inc/macro/pull/5601): Search mode's `/` toggle runs with the input focused. It is kept, and its behavior was checked here.
- [#317](https://github.com/macro-inc/macro/pull/317): holding a create key once created many documents. No repeat-firing path is reintroduced.
- [#40](https://github.com/macro-inc/macro/pull/40): `runWithInputFocused` decides whether a hotkey fires while an input has focus. The item hotkeys go back to each item's own value.
