---
pr: 7348
title: "fix(channels): keep a thread's document mention off the whole channel"
date: 2026-11-04
area: "channels"
crates:
  - "channels"
paths:
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): keep a thread's document mention off the whole channel

[#7348](https://github.com/macro-inc/macro/pull/7348), merged 2026-11-04.

## Symptom

A document mention in a thread reply notified even channel members who were outside the thread.

## Root cause

`ChannelSideEffectService::send_document_mention_notifications` used channel-wide recipients for a notification tied to the thread root.

## Fix

`crates/channels/src/domain/side_effects.rs` resolves reply mention recipients using thread participation. Top-level document mentions still use channel recipients.

## How it was found

A local reproduction with a channel member outside the thread showed a document-mention notification tied to the thread root.

## Prevention

`crates/channels/src/domain/side_effects/test.rs` adds `document_mentions_in_a_reply_notify_only_thread_participants`.

## Prior art

None found.
