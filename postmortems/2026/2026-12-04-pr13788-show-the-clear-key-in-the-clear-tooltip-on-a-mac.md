---
pr: 13788
title: "fix(search): show the clear key in the Clear tooltip on a Mac"
date: 2026-12-04
area: "search"
crates:
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13788-show-the-clear-key-in-the-clear-tooltip-on-a-mac.md"
severity: user-facing
source: written
---

# fix(search): show the clear key in the Clear tooltip on a Mac

[#13788](https://github.com/macro-inc/macro/pull/13788).

## Symptom

On a Mac, Cmd+Backspace clears the whole search field, but the tooltip on the field's × said only "Clear", so nothing on the button told people about the key.

## Root cause

[#13667](https://github.com/macro-inc/macro/pull/13667) added the clear key, registered on the field's scope with `TOKENS.soup.clearSearch` and listed in Command K, and kept the × as the other way to clear. The ×'s tooltip stayed a plain string, so it never picked up the key the field registers.

## Fix

The × tooltip shows the label and the key registered for `TOKENS.soup.clearSearch`, in the layout of the app's assembled tooltip with a shortcut. It does this only when the field has a clear key (`clearCommand.hotkey`). That key exists only on a Mac. Elsewhere, and in fields that register none, the tooltip stays "Clear".

## How it was found

Seen while verifying the search field's Escape fix.

## Prevention

A browser test sets a Mac platform before load and mounts the search field with the search bar's real clear key. It checks the tooltip shows "Clear⌘⌫" on hover and on keyboard focus, and that Cmd+Backspace from the line's start clears the field; this test fails on main. A second test pins Linux and checks the tooltip shows "Clear" alone, with Ctrl+Backspace still deleting a word.

## Prior art

- [#829](https://github.com/macro-inc/macro/pull/829): a tooltip lost its shortcut because it was a plain string. Render the registered token instead.
- [#3210](https://github.com/macro-inc/macro/pull/3210): build a tooltip's shortcut from the action's own token, never a borrowed one.
- [#8234](https://github.com/macro-inc/macro/pull/8234): Mail's tooltips show their keys from the hotkey tokens.
- [#13667](https://github.com/macro-inc/macro/pull/13667): introduced the clear key and the × as the way to clear.
