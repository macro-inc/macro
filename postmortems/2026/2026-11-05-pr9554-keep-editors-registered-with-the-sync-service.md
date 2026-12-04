---
pr: 9554
title: "fix(sync): keep editors registered with the sync service after a reconnect"
date: 2026-11-05
area: "sync"
crates:
  - "collaboration"
paths:
  - "packages/collaboration/src/sync-service/source.ts"
severity: user-facing
source: backfilled
---

# fix(sync): keep editors registered with the sync service after a reconnect

[#9554](https://github.com/macro-inc/macro/pull/9554), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

After any reconnect, the sync service no longer knows which peer an editor is. It keeps registered peer ids per connection, and the client sent them only when its sync engine started. Edits still sync, but on the new connection:

- blame records nothing for the editor's edits (no registered peer to attribute them to);
- `active_peers` leaves the editor out, so the AI editing worker treats the document as unwatched and plays its edits at the faster unwatched speed;
- when the editor leaves, the server can't clear its cursor for the others.

Reconnects are common: browser logs show 1,500–4,300 engine reconnects a day, more than engine starts. Reproduced against the sync-service Durable Object: `active_peers` lists the editor before a socket drop and is empty after the reconnect, even after an acknowledged edit.

## Fix

- `packages/collaboration/src/sync-service/source.ts`: `SyncServiceSource` remembers the peer ids passed to `registerPeerId` and re-sends them when a reconnect's initial sync arrives (both the normal reconnect path and a late initial sync), before emitting the `reconnect` event that replays unsent edits. The server ignores a peer id it already has for the connection.

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
