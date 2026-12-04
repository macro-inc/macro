---
pr: 9631
title: "fix(notifications-inbox): keep channel join requests out of the inbox"
date: 2026-11-05
area: "notifications-inbox"
crates:
  - "notification_inbox"
paths:
  - "crates/notification_inbox/src/domain/rows.rs"
severity: user-facing
source: backfilled
---

# fix(notifications-inbox): keep channel join requests out of the inbox

[#9631](https://github.com/macro-inc/macro/pull/9631), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Main doesn't compile. #8576 added the `ChannelAccessRequested` notification kind and #8719 added an exhaustive match over those kinds in `place_event`. Each was green without the other, so `notification_inbox` and everything that depends on it now fail with `E0004`, and every Rust PR rebased on main fails with them.

## Fix

Join requests get no row in the Notifications view, like the other kinds it doesn't show. They still reach the channel timeline and notifications. Listing them in that flagged view is a separate change.

Proved locally: `cargo check -p notification_inbox` fails with `E0004` without this line and passes with it, and the crate's 37 unit tests pass.

Created with Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
