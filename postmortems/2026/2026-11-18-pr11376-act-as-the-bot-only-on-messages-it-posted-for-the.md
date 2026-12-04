---
pr: 11376
title: "fix(messages): act as the bot only on messages it posted for the caller"
date: 2026-11-18
area: "messages"
crates:
  - "channels"
  - "messages"
paths:
  - "crates/channels/AGENTS.md"
  - "crates/channels/src/inbound/toolset.rs"
  - "crates/channels/src/inbound/toolset/test.rs"
  - "crates/messages/AGENTS.md"
  - "crates/messages/src/domain/models.rs"
  - "crates/messages/src/inbound/toolset.rs"
  - "crates/messages/src/inbound/toolset/test.rs"
severity: user-facing
source: backfilled
---

# fix(messages): act as the bot only on messages it posted for the caller

[#11376](https://github.com/macro-inc/macro/pull/11376), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The HTTP message routes, and the receipt rule in `crates/messages/AGENTS.md`,
use the caller's own receipt for every change except a new post. The AI tools
that change an existing message (`EditComment`, `DeleteComment`,
`EditChannelMessage`, `DeleteChannelMessage`) minted their bot's receipt for
any message that bot had sent, whichever user it had been posted for. They now
act as the bot only on a message the bot posted for the caller.

## Fix

- `Message::posted_by_bot_for(bot, user)` in
  `crates/messages/src/domain/models.rs`: true when `bot` sent the message and
  its `triggered_by` is `user`.
- `comment_author_write` (`crates/messages/src/inbound/toolset.rs`, behind
  `EditComment` and `DeleteComment`) and `require_message_author_write`
  (`crates/channels/src/inbound/toolset.rs`, behind `EditChannelMessage` and
  `DeleteChannelMessage`) mint the bot receipt only in that case, and the
  caller's receipt otherwise. The message service then applies its usual
  rules, as it does for the HTTP routes: an author changes their own message,
  an item's owner deletes any comment on it, and a channel member deletes a bot
  message in the channel.
- A bot message with no `triggered_by` is changed with the caller's receipt.
- The tool tests' fake message services now apply the service's authorship
  rule (the receipt's actor must be the stored sender; an owner may delete in a
  discussion). New cases cover bot messages posted for the caller, for another
  user and for no one, on roots and replies.
- `crates/messages/AGENTS.md` and `crates/channels/AGENTS.md` state the rule
  for the tools.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
