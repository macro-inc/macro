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
source: enriched
---

# fix(notifications-inbox): keep channel join requests out of the inbox

[#9631](https://github.com/macro-inc/macro/pull/9631), merged 2026-11-05.

## Symptom

The Rust build of `notification_inbox` failed with E0004.

## Root cause

The exhaustive match in `rows.rs` did not cover the concurrently added `ChannelAccessRequested` variant.

## Fix

Route the new variant to the no-row match arm in `place_event`. Join requests continue to reach their existing channel notification surfaces.

## How it was found

A local crate check reproduced the missing match arm.

## Prevention

No new regression test added.

## Prior art

- [#8576](https://github.com/macro-inc/macro/pull/8576): It added the notification kind.
- [#8719](https://github.com/macro-inc/macro/pull/8719): It added the exhaustive match.
