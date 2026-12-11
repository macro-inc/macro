---
pr: 1089
title: "fix(agents): take you to your message when you send while scrolled up"
date: 2026-12-11
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/state/pinned-prompt.ts"
  - "apps/web/src/features/block-agent/state/pinned-prompt.test.ts"
  - "postmortems/2026/2026-12-11-pr1089-take-you-to-your-message-when-you-send-while-scrolled-up.md"
severity: user-facing
source: written
---

# fix(agents): take you to your message when you send while scrolled up

[#1089](https://github.com/macro-inc/macro-internal/pull/1089).

## Symptom

In an agent conversation, sending a message while scrolled up left the view
where it was. The message and the start of the reply arrived below the view,
and you had to scroll down to find them. This happened on phones and desktop.

## Root cause

The transcript's `ThreadList` follows new rows only while the reader is
pinned to the end (`followOnAppend`), so that reading older history is never
interrupted. A send from the reader was treated like any other appended row:
nothing in the transcript told the list that this row was the reader's own
action and should bring them to the end.

## Fix

`sentPromptKey` returns the row key of the newest user message that is not a
control, while the fold still marks it `pending` (an action this client
issued that the log has not confirmed). When that key changes to a new
prompt, the transcript scrolls to the latest on the next frame, through the
same navigation as the jump-to-latest button, and clears any search
highlight. A streaming reply, a prompt sent from another device, and Stop or
a model or setting change (pending user rows too) never produce such a key,
so a reader further up keeps their place in those cases.

## How it was found

Noticed while checking the phone prompt-pinning work on dev: after sending
from a few screens up, the new message and reply were out of view.

## Prevention

Unit tests on `sentPromptKey` cover a pending prompt, the prompt once
confirmed, a reply streaming below a pending prompt, the agent alone writing,
and a Stop sent after a confirmed prompt. An independent review found the
Stop and model-change case before merge. The scroll itself was checked on a
dev build at phone and desktop sizes: a send from scrolled up lands at the
end, while scrolling up during a reply, or pressing Stop there, keeps the
position.

## Prior art

- [2025-12-11 pr547](../2025/2025-12-11-pr547-scroll-to-bottom-for-channel-new-message.md):
  a channel's own send didn't scroll to the bottom because the scroll was
  gated on already being near the bottom. An own send needs an explicit jump,
  not the follow-the-end path.
- [2026-09-08 pr6247](2026-09-08-pr6247-fix-pin-to-bottom.md): channel sends
  keep the end pin while the optimistic row is replaced by the acknowledged
  one, which is the follow behavior a send from the bottom relies on.
- [2026-11-13 pr9767](2026-11-13-pr9767-allow-expanding-collapsed-tool-calls-while.md):
  the transcript's disclosure hold. `scrollToLatest` releases it, which is
  right after an explicit send.
- #206 (58a45a8650d) pinned the latest prompt over the transcript; the new
  helper sits next to its `latestPrompt`.
