---
pr: 1063
title: "fix(agents): let the prompt scroll away with a phone conversation"
date: 2026-12-11
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/state/pinned-prompt.test.ts"
  - "apps/web/src/features/block-agent/ui/PinnedPrompt.tsx"
  - "apps/web/src/lib/core/util/plain-message-line.ts"
  - "postmortems/2026/2026-12-11-pr1063-let-the-prompt-scroll-away-with-a-phone-conversation.md"
severity: user-facing
source: written
---

# fix(agents): let the prompt scroll away with a phone conversation

[#1063](https://github.com/macro-inc/macro-internal/pull/1063).

## Symptom

On a phone, a full-width pill with the latest prompt stayed pinned under the header for as long as the reader was in the reply. It covered a line of the reply, and a mention ran into the word typed after it ("launch notesis this right?"), on desktop too.

## Root cause

#206 pinned the latest prompt on every surface. On a phone's narrow column the floating header, the pill and the jump-to-latest button left little of the reply in view. The pill's text came from `plainMessageLine`, which flattens a mention chip to its name with nothing around it. The composer adds no space after a picked mention, so a word typed straight after the chip joined it.

## Fix

`Transcript` picks no prompt to pin on touch, so phones and tablets pin nothing, and the touch-only pill offset is gone. Desktop keeps the pill. `plainMessageLine` puts a space after a mention's closing tag when a letter, a digit or another mention follows it.

## How it was found

An internal user's phone report. Desktop's run-together text was reproduced on dev by picking a mention and typing straight after it.

## Prevention

`pinned-prompt.test.ts` checks that a mention followed directly by a word or by another mention stays a separate word; it fails without this change. The touch rule is one condition inside `Transcript`, which no unit or fixture test renders without a live session, so it was checked on a dev build at phone and tablet sizes instead.

## Prior art

- #206 (`58a45a8650d`): pinned the latest prompt over agent transcripts on every surface, including touch.
- `postmortems/2026/2026-03-04-pr1784-chat-names-contain-raw-mention-data.md`: one-line text built from Markdown must go through the mention-aware flattening, which this fix extends.
- `postmortems/2026/2026-12-10-pr764-agent-composer-cutoff.md`: the same phone session layout, where floating chrome over the transcript hid its tail.
