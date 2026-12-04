---
pr: 5458
title: "fix(channels): broadcast message edits to channel participants"
date: 2026-08-06
area: "channels"
crates:
  - "channels"
paths:
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
severity: user-facing
source: backfilled
---

# fix(channels): broadcast message edits to channel participants

[#5458](https://github.com/macro-inc/macro/pull/5458), merged 2026-08-06.

## Symptom

Top-level and threaded message edits now use the same active channel audience for realtime updates. Notification behavior, persistence, and authorization are unchanged.

## Root cause

Threaded message patches used the recorded thread participant list for realtime recipients. Channel members who were viewing a thread but had not posted or been mentioned could retain stale message content until refreshing.

## Fix

- broadcast message-content edits to every active channel participant
- keep thread participation scoped to notification targeting rather than realtime cache consistency
- update domain tests to cover passive channel members receiving threaded edits

## How it was found

_not recorded_

## Prevention

- `cargo test -p channels --features ports` (118 passed)
- `cargo test -p channel_bots handle_patches_thinking_message_with_reply`
- `cargo clippy -p channels --features ports --tests -- -A clippy::unnecessary-to-owned -D warnings`
- `cargo fmt --all -- --check`
- `git diff --check`

## Prior art

_not recorded_
