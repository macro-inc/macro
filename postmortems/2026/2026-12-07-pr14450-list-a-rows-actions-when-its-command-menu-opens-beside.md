---
pr: 14450
title: "fix(mail): list a row's actions when its command menu opens beside another split"
date: 2026-12-07
area: "mail"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/tests/email-e2e/organise-menus.spec.ts"
  - "postmortems/2026/2026-12-07-pr14450-list-a-rows-actions-when-its-command-menu-opens-beside.md"
severity: user-facing
source: written
---

# fix(mail): list a row's actions when its command menu opens beside another split

[#14450](https://github.com/macro-inc/macro/pull/14450), opened 2026-12-07.

## Symptom

With a thread open in another split, pressing a Mail row's lightning button ("Open command menu") opened the command menu with "No results found" instead of the row's actions. Any row did this while another split was active; a second press worked.

## Root cause

In entity-action mode the command menu reads the active scope's commands once, as it mounts, and drops those whose condition is false. Mail's row commands require the list's split to be active (`listHasKeyboard` in `EmailList.tsx`), but a press activates its split only from the split focus tracker's debounced focus effect, about 40 ms later. The button's click opened the menu first, while the other split was still active, and the menu's input then took focus, so the list's split never became active for that opening.

## Fix

The row's `onCommands` handler calls `panel.handle.activate()` before opening the menu, so the list's split is active when the menu reads its commands.

## How it was found

Seen while verifying another Mail fix on a PR preview and on dev; reproduced on dev with throwaway threads in two splits.

## Prevention

An email browser test in `organise-menus.spec.ts` opens one thread with Shift+click, then runs Mark done from another row's lightning button and checks that row leaves the inbox while the open thread stays. It fails on the previous bundle with "No results found" for Gmail and Outlook.

## Prior art

- [#8669](https://github.com/macro-inc/macro/pull/8669): Home's row press cancels focus, so it activates Home's split before opening; the same fix shape.
- [#13112](https://github.com/macro-inc/macro/pull/13112): the split focus tracker's delayed activation left the old split active after a click; same lag.
- [#13093](https://github.com/macro-inc/macro/pull/13093), [#13117](https://github.com/macro-inc/macro/pull/13117): late focus effects can override an explicit activation; here the focus change comes before the activation, so the tracker's settle check leaves it alone.
