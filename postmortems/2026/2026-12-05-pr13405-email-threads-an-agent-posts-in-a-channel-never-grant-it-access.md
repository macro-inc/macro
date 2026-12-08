---
pr: 13405
title: "fix(channels): email threads an agent posts in a channel never grant it access"
date: 2026-12-05
area: "channels"
crates:
  - "channels"
paths:
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/domain/message_delivery.rs"
  - "crates/channels/src/domain/message_delivery/test.rs"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/reference_sharing.rs"
  - "crates/channels/src/domain/reference_sharing/test.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
severity: user-facing
source: written
---

# fix(channels): email threads an agent posts in a channel never grant it access

[#13405](https://github.com/macro-inc/macro/pull/13405), merged 2026-12-05.

## Symptom

An agent (a bot or an agent teammate account) that linked an email thread in a
channel message (a card, a mention, an attachment, or an email card in a bot's
Markdown) gave the whole channel View access to the thread, though nobody chose
to share it.

## Root cause

Channel message delivery granted the channel View on every referenced item,
whoever wrote the message. Email is private by default, so a reference an agent
wrote was a share no person decided on.

## Fix

`reference_sharing::shared_by_posting(item_type, author)` is an exhaustive
match on the reference type and the author: an email thread written by an agent
grants nothing; a person's post keeps today's behavior. Delivery treats a bot
sender as an agent and asks `ChannelRepo::is_agent_account` for a user sender,
only when the message links an email thread; a failed lookup counts as an agent.

## How it was found

Code reading while building agent entity cards in DMs.

## Prevention

`message_delivery/test.rs` covers an agent teammate's and a bot's email
reference granting nothing while their documents still grant, a person's email
reference still granting, and no lookup for a post without an email thread;
`reference_sharing/test.rs` covers the policy table.

## Prior art

- [#9325](https://github.com/macro-inc/macro/pull/9325): sharing on agent posts depends on the recorded bot attribution; read the author where the message is delivered.
- [#9134](https://github.com/macro-inc/macro/pull/9134): items a bot creates for a request are shared on purpose; the email exclusion stays narrow.
- [#7608](https://github.com/macro-inc/macro/pull/7608): per-type sharing rules belong in the delivery path's type match, not in the generic View grant.
- [#6139](https://github.com/macro-inc/macro/pull/6139): realtime fan-out treats a channel as an access source for references; it follows the same grants.
