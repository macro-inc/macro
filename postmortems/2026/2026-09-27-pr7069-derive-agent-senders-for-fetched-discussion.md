---
pr: 7069
title: "fix(web): derive agent senders for fetched discussion threads"
date: 2026-09-27
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/messages/document-messages.ts"
  - "apps/web/src/lib/queries/messages/message-sender.ts"
  - "apps/web/src/lib/queries/messages/sync.ts"
  - "apps/web/src/lib/queries/messages/tests/message-sender.test.ts"
  - "apps/web/src/lib/queries/messages/tests/sync.test.ts"
  - "apps/web/src/lib/queries/messages/thread-replies.ts"
  - "apps/web/src/lib/service-clients/service-storage/messages.ts"
severity: user-facing
source: backfilled
---

# fix(web): derive agent senders for fetched discussion threads

[#7069](https://github.com/macro-inc/macro/pull/7069), merged 2026-09-27.

## Symptom

In the unified document discussions, a comment posted live by an agent rendered with the generic name **"Bot"** and no `from <user>` label until the page was refreshed, after which it showed the bot's real name (e.g. "Bingus · Agent · from …").

## Root cause

The backend already sends `bot_profile` and `triggered_by` on both the REST thread response and the `message_update` event. On the client:

- The live event is normalized into the timeline cache (`normalizeMessageSender` derives `sender` from `bot_profile` / `triggered_by`).
- For a document root, `loadDocumentRootState` then fetches `/threads/{id}` to get the anchor and writes the **raw** response into the thread cache. That cache is what the margin renders via `MessageThreadById`, and nothing ever derived `sender` for thread responses, so `getBotDisplayName` fell back to `"Bot"` and `FromPill` had no `triggered_by`.
- On reload, the thread is seeded from the (normalized) timeline instead, which is why a refresh "fixed" it.

`threadRepliesQueryOptions` had the same gap for any thread fetched on its own (e.g. more replies than the preview holds).

## Fix

- Add `normalizeMessageThreadSenders` and a single `fetchMessageThread` used by the thread query, the live root load in `sync.ts`, and `fetchDocumentThreads`, so a thread never enters the cache without derived senders.
- Type `MessageThread` in the service client with the augmented `Message` so `root`/`replies` carry the optional `sender`, like `MessageListItem` already does.

## How it was found

_not recorded_

## Prevention

- New unit tests: `normalizeMessageThreadSenders`, the thread query fn, and the live document root path now assert the cached root/replies carry the bot name and `triggered_by`. All three fail on the previous code and pass now.
- `apps/web`: `bun run test` (937 files, 8673 tests pass), `bun run check` (tsc + biome), `just check`.
- Browser walkthrough on the local stack: created a bot "Bingus" with a token and posted inline comments through the editing worker + messages API (the same path as `CommentOnDocumentText`) while the document was open.

Before (live comment, fix stashed): "Bot · Agent", no `from` label.

[Live agent comment before the fix showing Bot](https://cursor.com/agents/bc-471e543c-12fa-4df4-99dd-19ecca42d866/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2F02-live-comment-before-fix.png)

After (new live comment at 2:08 AM, no reload): "Bingus · Agent · from teo-test@macro.local".

[Live agent comment after the fix showing Bingus with from label](https://cursor.com/agents/bc-471e543c-12fa-4df4-99dd-19ecca42d866/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2F04-live-comment-after-fix.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-471e543c-12fa-4df4-99dd-19ecca42d866?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-471e543c-12fa-4df4-99dd-19ecca42d866&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
