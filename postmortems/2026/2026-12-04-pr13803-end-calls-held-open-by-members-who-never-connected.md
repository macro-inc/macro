---
pr: 13803
title: "fix(calls): end calls held open by members who never connected"
date: 2026-12-04
area: "calls"
crates:
  - "call"
paths:
  - "crates/call/AGENTS.md"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/domain/service/reconcile.rs"
  - "crates/call/src/domain/service/test.rs"
  - "crates/call/src/domain/service/test/orphan_rooms.rs"
severity: user-facing
source: written
---

# fix(calls): end calls held open by members who never connected

[#13803](https://github.com/macro-inc/macro/pull/13803), merged 2026-12-04.

## Symptom

A channel showed "Call in progress" with the caller's avatar, but everyone who
joined found an empty room with only themselves, for up to two minutes, until
the call ended on its own.

## Root cause

Starting or joining a call records the member when the RTC token is issued,
before the client connects. The caller's client never connected and never
left, so the database kept them as an active participant. `reconcile_call`
only marked someone absent from the room as left 2 minutes after they joined
(`RECONCILE_GRACE`), and the `participant_left` webhook re-counted database
rows only, so the phantom member kept the call open after the real
participants left, and the channel banner (which lists database participants)
showed them in it.

## Fix

A member still missing from the RTC room `CONNECT_GRACE` (30 s; the web client
gives up 15 s after its token and leaves) after joining is marked left by
`drop_absent_members`. It runs on every `participant_left` webhook as well as
in the minute sweeper, and the sweeper ends a call that this leaves empty even
when the call is young. A late connection is re-added by `participant_joined`.
While real participants stay in the call, a member who never connected can
still show for up to about 90 s (30 s, then the next sweep). The 30 s window
rests on the web and native clients' 15 s connect deadline; an agent's join
time from token to connect was not measured.

## How it was found

An internal user's report with screenshots. The call record's participant
history showed the caller's row with the start request's `joined_at` and no
`left_at`, never refreshed by a `participant_joined` webhook; client call
events showed others joining and leaving an empty room. Server logs were not
available.

## Prevention

Service tests: a departure ends a call whose remaining member never connected;
it keeps a member inside the connect window without reading the room, keeps a
connected member, and still runs the empty-call check when the room lookup
fails; the sweeper ends a young call whose only member never connected.

## Prior art

- [#8500](https://github.com/macro-inc/macro/pull/8500): server, RTC and client views of a call drift; the server reconciles against the room.
- [#8693](https://github.com/macro-inc/macro/pull/8693): a departure webhook can archive a call before the explicit leave arrives; leave already tolerates that.
- [#10373](https://github.com/macro-inc/macro/pull/10373): rejoin by call id, so an archived call isn't replaced by a new one.
