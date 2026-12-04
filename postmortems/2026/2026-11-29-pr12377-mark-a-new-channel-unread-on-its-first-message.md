---
pr: 12377
title: "fix(channels): mark a new channel unread on its first message"
date: 2026-11-29
area: "channels"
crates:
  - "channels"
  - "integration_tests"
  - "local_e2e"
  - "messages"
  - "web"
paths:
  - "apps/web/tests/channels-e2e/harness/management.ts"
  - "apps/web/tests/channels-e2e/ledger/intermittent-defects.tsv"
  - "apps/web/tests/channels-e2e/members.spec.ts"
  - "apps/web/tests/channels-e2e/messages.spec.ts"
  - "apps/web/tests/channels-e2e/unread.spec.ts"
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/side_effects.rs"
  - "crates/channels/src/domain/side_effects/test.rs"
  - "crates/channels/src/domain/side_effects/test/mention_fallback.rs"
  - "crates/integration_tests/local_e2e/tests/channel_mutations.rs"
  - "crates/messages/AGENTS.md"
  - "docs/agent-guide/channels.md"
  - "docs/design/call-chat-in-channel.md"
severity: user-facing
source: enriched
---

# fix(channels): mark a new channel unread on its first message

[#12377](https://github.com/macro-inc/macro/pull/12377), merged 2026-11-29.

## Symptom

The first message in a new named channel could fail to make it unread for existing recipients. The channel end-to-end case failed consistently on main.

## Root cause

The first message reached these recipients as an invite, which did not mark the channel row unread under sidebar rules.

## Fix

Send the ordinary message notification from `send_first_message_notifications` to existing accounts. Keep email invitations for people without accounts and retain the mention fallback.

## How it was found

The UNR-09 end-to-end case failed in all 130 runs measured in the PR body.

## Prevention

Update notification cases in `crates/channels/src/domain/side_effects/test.rs` and `test/mention_fallback.rs`, plus the channel mutation and browser suites.

## Prior art

- [#11276](https://github.com/macro-inc/macro/pull/11276): Earlier implementation of first-message unread behavior for DMs and group chats.
- [#12028](https://github.com/macro-inc/macro/pull/12028): Narrowed the Chat unread indicator to rows shown in the sidebar.
