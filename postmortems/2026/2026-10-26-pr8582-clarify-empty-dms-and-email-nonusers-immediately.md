---
pr: 8582
title: "fix(channels): clarify empty DMs and email nonusers immediately"
date: 2026-10-26
area: "channels"
crates:
  - "channels"
  - "invite_email"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/DirectMessageEmptyState.tsx"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/dm_email.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "crates/channels/src/outbound/notification_sender.rs"
  - "crates/channels/src/outbound/notification_sender/test.rs"
  - "crates/invite_email/AGENTS.md"
  - "crates/invite_email/src/lib.rs"
  - "crates/invite_email/src/test.rs"
  - "docs/agent-guide/channels.md"
  - "docs/proof/dm-empty-state/README.md"
  - "docs/proof/dm-empty-state/desktop.png"
  - "docs/proof/dm-empty-state/narrow.png"
severity: user-facing
source: enriched
---

# fix(channels): clarify empty DMs and email nonusers immediately

[#8582](https://github.com/macro-inc/macro/pull/8582), merged 2026-10-26.

## Symptom

An empty address-book DM did not explain how an unregistered contact would receive messages. Later messages could be skipped or suppressed by the invitation limit.

## Root cause

The immediate email path covered only the initial unmentioned message, and the invitation rate limit did not distinguish individual messages.

## Fix

`Channel.tsx` renders `DirectMessageEmptyState` for empty human DMs. Channel delivery queues nonuser DM messages immediately and deduplicates retries by message and recipient.

## How it was found

_not recorded_

## Prevention

`crates/channels/src/domain/side_effects/test.rs`, `crates/channels/src/outbound/notification_sender/test.rs`, and `crates/invite_email/src/test.rs` cover delivery and rate-limit behavior.

## Prior art

- [#7964](https://github.com/macro-inc/macro/pull/7964): Distinguished DM invitation email from channel invites.
