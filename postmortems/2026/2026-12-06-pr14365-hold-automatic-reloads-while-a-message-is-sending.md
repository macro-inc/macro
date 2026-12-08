---
pr: 14365
title: "fix(messages): hold automatic reloads while a message is sending"
date: 2026-12-06
area: "messages"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/create-input-commands.ts"
  - "apps/web/src/features/channel/Input/tests/create-input-commands.test.ts"
  - "apps/web/src/lib/queries/messages/mutations.ts"
  - "apps/web/src/lib/queries/messages/tests/mutations.test.tsx"
severity: user-facing
source: written
---

# fix(messages): hold automatic reloads while a message is sending

[#14365](https://github.com/macro-inc/macro/pull/14365).

## Symptom

When the app reloaded itself while a message was being sent, the message
showed twice: once in the channel, and again in the composer as an unsent
draft. Sending that draft would post it a second time. The channels
end-to-end test REC-02 failed this way on main.

## Root cause

When a lazy chunk fails to load, `recoverFromFailedLoad` reloads at once if
the reload loses nothing: the device is online, nothing holds reloads, and no
text is being written. The composer clears when a message is sent, before the
server answers, so a message on its way counted as nothing to lose. The
reload cut its request off after the server had stored it. The request's
failure reached the page as it unloaded, and the send's failure path put the
text back in the stored draft, which the reloaded page showed beside the
stored message. Had the server not stored it yet, the message would have
been lost with no draft to show for it.

## Fix

The send mutation holds automatic reloads from its optimistic insert until
the task after its callbacks have finished, also those a surface passes to
the hook, as uploads and calls do, so the surface that sent it has put a
failed draft back first. Each run holds once, and a failure releases even
when a callback throws. The composer holds them too, from its clear until
its `onSend` settles and a failed draft is back, which also covers a
surface that creates the conversation before sending. A chunk that fails
meanwhile offers the reload on the rail instead of reloading.

## How it was found

REC-02 failed on main after a reload during a send. Its traces show lazy
chunks failing with `ERR_NETWORK_CHANGED` just after the connection came back,
then the page reloading while the message written offline was being sent. A
probe that holds the send's response after the server stored it and fires a
failed chunk load meanwhile showed the message in the channel and in the
composer on every run, with `failed_load_recovery` as the reload's reason.

## Prevention

`mutations.test.tsx` checks that a send holds automatic reloads until the
sender has heard that the server stored or refused it, also when a failure
callback throws, waits for an awaiting failure callback, and leaves no hold
when the same variables are sent twice; and
`create-input-commands.test.ts` that the composer holds them until the
message is delivered or its draft is back, and leaves none when its clear
throws. REC-02 covers the reconnect path end to end.

## Prior art

- [#8217](https://github.com/macro-inc/macro/pull/8217)
  `postmortems/2026/2026-11-01-pr8217-recover-from-native-and-lazy-chunk-build-skew.md`:
  added the immediate failed-load reload when it is safe, judged by holds and
  the text in the focused field.
- [#7246](https://github.com/macro-inc/macro/pull/7246)
  `postmortems/2026/2026-10-28-pr7246-clear-the-composer-before-a-sent-message-paints.md`:
  clears the composer before delivery and restores it on failure, so the
  focused field no longer shows a message that is still on its way.
- [#9273](https://github.com/macro-inc/macro/pull/9273)
  `postmortems/2026/2026-11-04-pr9273-keep-native-sign-in-alive-through-app-update.md`:
  the same fix for the native sign-in sheet; work only this page holds takes
  an automatic reload hold.
