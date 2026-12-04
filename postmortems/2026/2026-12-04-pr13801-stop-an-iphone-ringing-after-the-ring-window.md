---
pr: 13801
title: "fix(calls): stop an iPhone ringing after the ring window, not for the whole call"
date: 2026-12-04
area: "calls"
crates:
  - "call"
  - "web"
  - "sdk"
paths:
  - "apps/web/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/RingStatePoller.swift"
  - "crates/call/AGENTS.md"
  - "crates/call/src/domain/models.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/domain/service/test.rs"
  - "docs/development/android.md"
  - "packages/sdk/src/entities/calls/call-record.ts"
severity: user-facing
source: written
---

# fix(calls): stop an iPhone ringing after the ring window, not for the whole call

[#13801](https://github.com/macro-inc/macro/pull/13801), merged 2026-12-04.

## Symptom

An iPhone rung for a channel call by PushKit and CallKit kept ringing for the
whole length of the call (here about two minutes) when the member neither
answered nor declined. The web app stops ringing after 30 s, Android after 60 s.

## Root cause

Nothing bounded the native iPhone ring. `resolve_ring_status`
(`crates/call/src/domain/service.rs`) answered `ringing` for as long as the
call was live and the member had not joined or declined, with no window. The
iPhone's `RingStatePoller` polls that answer for 60 s and then stopped polling,
"leaving the ring as-is", and nothing else ends a CallKit ring locally, so after
60 s the phone rang until the call ended.

## Fix

The server answers `ended` once `RING_WINDOW` (30 s, the web ringer's
`MAX_RING_DURATION_MS`) has passed since the call started, for a member who has
neither joined nor declined; `answered` and `declined` are unchanged. Shipped
iPhone and Android builds already stop on `ended`, so this fixes them without
an app release. The iPhone poller now also ends the ring itself, as
`unanswered`, when its 60 s window runs out with no answer (polls failing, or
an endpoint refusing them), clearing state and telling the web layer the same
way a server resolution does.

## How it was found

A user report of an iPhone that kept ringing during a channel call. APM showed
the native poller's `GET /call/ring-status/{id}` requests for that call, and
reading the server and poller code showed neither side ever ends the ring.

## Prevention

Unit tests in the call crate for `resolve_ring_status` inside and after the
window, answer and decline after it, and `get_ring_status` for a call past its
window. The call crate's AGENTS.md records the window and that a ring must end
with a status shipped clients know.

## Prior art

- [#7092](https://github.com/macro-inc/macro/pull/7092): added the ring-status poller and `resolve_ring_status` with no ring window; ring state is server-derived, so the window belongs in the server answer.
- [#8500](https://github.com/macro-inc/macro/pull/8500): end the CallKit call on every terminal state rather than just stop polling and leave the UI up.
- [#9142](https://github.com/macro-inc/macro/pull/9142): Android's `RingPolicy` already ends a ring at a fixed window; the model for the iPhone fallback.
- [#11908](https://github.com/macro-inc/macro/pull/11908): the web ring deadline belongs to the call and is set once, never renewed by a re-delivered push or a poll.
- [#4024](https://github.com/macro-inc/macro/pull/4024): every exit path, timeout included, must tear the ring down.
