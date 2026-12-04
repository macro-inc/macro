---
pr: 13313
title: "fix(suggestions): reply drafts answer the thread's newest message"
date: 2026-12-03
area: "suggestions"
crates:
  - "sdk"
  - "suggestions"
paths:
  - "crates/suggestions/src/domain/prompt.md"
  - "crates/suggestions/src/domain/prompt.rs"
  - "packages/sdk/src/entities/email/thread.ts"
severity: user-facing
source: backfilled
---

# fix(suggestions): reply drafts answer the thread's newest message

[#13313](https://github.com/macro-inc/macro/pull/13313), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Suggestion reply drafts sometimes appear under an older email in a thread instead of answering the newest one. The suggestions generation brief (`crates/suggestions/src/domain/prompt.md`) gives the session example programs that read a thread's messages with `thread.messages()` and take the **last** element. That endpoint returns the newest 5 messages **newest first** (`ORDER BY internal_date_ts DESC`, default limit 5), so the last element is the oldest of those 5:

- The reply-draft example passed it as `replyingTo` and addressed the draft to its sender. The web app shows a draft under the message it replies to, so the draft appeared under an older email.
- The research program's inbox map reported it as each thread's latest message, so the session also read stale thread state.

The draft example came from #10182.

## Fix

- Reply-draft example: take the first message (`const [newest] = await thread.messages()`), and skip the draft when its sender is one of the user's inbox addresses (`macro.email.links()`, `Link.emailAddress()`) or it has no sender. The brief states the order and the rule, and its SDK reference (`SYMBOLS`, `FIELDS_OF` in `prompt.rs`) now includes `EmailNamespace.links` and `Link`'s fields.
- Inbox map: take `sent[0]` instead of `sent[sent.length - 1]`.
- `EmailThread.messages` JSDoc says it lists newest first, the newest 5 unless `limit` (at most 100) says otherwise. Sessions read this doc through the code-mode reference.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
