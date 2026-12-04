---
pr: 6187
title: "fix(channel): start typing from composer text changes"
date: 2026-09-03
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): start typing from composer text changes

[#6187](https://github.com/macro-inc/macro/pull/6187), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

Opening a channel mounted `ChannelInput` and `MarkdownShell` pushed the empty initial value through `onChange`. That path called `typingTracker.keystroke()`, so other people saw "X is typing" even when nobody typed.

Typing should mean the user edited the live composer. Hydrate, draft restore, and `restoreSnapshot` are not edits.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Red then green: `input-slots.test.tsx` "does not start typing when the editor hydrates an empty composer". Before the fix, `onStartTyping` fired once on mount. After, it stays at 0 until the markdown value changes after connect. Extra cases cover draft hydrate and `restoreSnapshot`. Isolated run after the type default: 12 passed.
- Two-user Playwright against the local stack. Before the fix, Alice and Bob each `POST /channels/:id/typing` with `{"action":"start"}` on open, then `stop` 2s later. After the fix, open sends no typing posts. Bob's keystrokes send `start`, and Alice sees `bob-typing-script is typing`.
- CI on `c3dc32497`: Web App Typecheck, Test, Build, and Web App Status Check are green. The earlier Typecheck failure was `TS18048` on `previous.trim()`.

[Alice after Bob opens the channel, no typing indicator](https://cursor.com/agents/bc-c0078e87-0eec-4ed7-a971-68f85f631e69/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Falice_after_bob_open_with_seed.png)
[Alice sees bob-typing-script is typing after Bob types](https://cursor.com/agents/bc-c0078e87-0eec-4ed7-a971-68f85f631e69/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Falice_sees_bob_is_typing.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-c0078e87-0eec-4ed7-a971-68f85f631e69?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c0078e87-0eec-4ed7-a971-68f85f631e69&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
