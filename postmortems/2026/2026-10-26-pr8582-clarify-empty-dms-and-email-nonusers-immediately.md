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
source: backfilled
---

# fix(channels): clarify empty DMs and email nonusers immediately

[#8582](https://github.com/macro-inc/macro/pull/8582), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Address-book DMs open to a blank conversation, leaving new users unsure whether a contact who has not joined Macro will receive their message. Only the first unmentioned message used the immediate invitation email path; later messages were skipped for nonusers, and the invitation rate limit could suppress messages for a week.

## Fix

- Show a centered “Say hello” state using the existing 3D conversations illustration, with clear email-delivery copy above the composer. Loading, populated timelines, and agent DMs retain their existing UI.
- Route human DM messages to nonusers through the existing immediate email queue, including follow-ups, mentions, and replies. Empty DM creation stays silent; registered-user, bot, and silent-message policies stay intact.
- Key message-email rate limits by message and recipient so retries deduplicate without suppressing later messages or another recipient. Keep ordinary channel invitation limits unchanged.
- Document the empty state and delivery behavior in the channel guide and owning directory guides.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
