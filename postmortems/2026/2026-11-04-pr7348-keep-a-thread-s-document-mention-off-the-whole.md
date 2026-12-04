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
source: backfilled
---

# fix(channels): keep a thread's document mention off the whole channel

[#7348](https://github.com/macro-inc/macro/pull/7348), merged 2026-11-04.

## Symptom

Mentioning a document inside a **thread reply** sent a `document_mention` notification to every member of the channel. Because that notification is filed against the thread root (`secondary_event_item_type = channel_message`, id = thread root), channel members who never joined the thread were pulled into it: they got a thread-scoped notification (and push) for a conversation they were not part of, while the reply itself only notifies the thread's participants.

Reproduced on the local stack with a three-member channel where only two people were in the thread:

```
bystander (channel member, never in the thread):
  - channel_mention
  - document_mention [thread 01a0f94c-73b0-7d3f-93e3-e9fba6bf771e]   <-- bug
  - channel_invite
```

## Root cause

_not recorded_

## Fix

`ChannelSideEffectService::send_document_mention_notifications` now picks its recipients the same way the reply notification does when the message has a `thread_id`: the thread's participants, minus the sender. A top-level document mention is unchanged — it still reaches everyone in the channel, who can see the message there anyway.

## How it was found

_not recorded_

## Prevention

Same scenario against the rebuilt backend:

```
replier (thread participant):
  - channel_message_reply [thread 01a0f9a1-ce3a-78a7-83a2-316ee9568ba5]
  - document_mention     [thread 01a0f9a1-ce3a-78a7-83a2-316ee9568ba5]
  - channel_mention
  - channel_invite
bystander (channel member, never in the thread):
  - channel_mention
  - channel_invite                                                     <-- no thread notification
```

A top-level mention of the same document in the same run still delivered `document_mention` (no thread id) to both the participant and the bystander.

- New regression test `document_mentions_in_a_reply_notify_only_thread_participants`; `cargo test -p channels --all-features` passes (384 tests).
- `just check` and `just rust-check` pass.
- Browser check on the local stack: the thread participant still sees the thread and the document-mention chip in Home and in the channel.

[Thread participant Home view after the fix](https://cursor.com/agents/bc-8cae32d7-b88c-4a7f-8944-ba3a6c297767/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-fix-thread-participant-home-view.webp)
[Thread participant sees the document mention in the thread](https://cursor.com/agents/bc-8cae32d7-b88c-4a7f-8944-ba3a6c297767/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-fix-thread-participant-channel-thread-view.webp)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-8cae32d7-b88c-4a7f-8944-ba3a6c297767?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-8cae32d7-b88c-4a7f-8944-ba3a6c297767&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
