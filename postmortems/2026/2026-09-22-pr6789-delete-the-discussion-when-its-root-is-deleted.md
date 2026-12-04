---
pr: 6789
title: "fix(messages): delete the discussion when its root is deleted"
date: 2026-09-22
area: "messages"
crates:
  - "messages"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/create-delete-message-confirmation.tsx"
  - "apps/web/src/features/channel/Channel/tests/create-delete-message-confirmation.test.tsx"
  - "apps/web/src/lib/queries/messages/mutations.ts"
  - "apps/web/src/lib/queries/messages/reconcile.ts"
  - "apps/web/src/lib/queries/messages/sync.ts"
  - "apps/web/src/lib/queries/messages/tests/mutations.test.tsx"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/messages/src/domain/api.rs"
  - "crates/messages/src/domain/service.rs"
  - "crates/messages/src/domain/service/test.rs"
  - "crates/messages/src/inbound/axum_router.rs"
  - "crates/messages/src/outbound/pg_message_repo/test.rs"
  - "docs/AGENT_GUIDE/documents.md"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(messages): delete the discussion when its root is deleted

[#6789](https://github.com/macro-inc/macro/pull/6789), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Deleting the first message of a document comment now deletes the comment. Until now it
deleted exactly that message and nothing else: the root became a tombstone, every reply
stayed live and repliable under "This message was deleted.", and the anchor stayed attached
to the document, so a removed comment kept its highlight in the text and kept collecting
replies. The teardown this needs already existed as thread deletion — it tombstones the root
and all replies in one statement, drops a placeable PDF anchor, releases a highlight, marks
the thread deleted, and deliberately keeps a Markdown anchor on the dead thread so the mark
can still be cleared from a closed document — so a root delete on a discussion parent now
runs that instead of the single-message delete, and returns the root's tombstone as before.
The endpoint's response shape is unchanged; the committed fact changes from `message_deleted`
to `thread_updated`, which is what thread deletion already published. That also means a
document root delete no longer puts a `message.deleted` on the `macro.messages` topic — thread
state has never been on that topic, and the only in-repo subscriber (agent_trigger) derives no
trigger from `message.deleted`, so nothing downstream reads it today.

**Authorization moves to the thread-level policy.** Deleting a root destroys replies other
people wrote, so `delete` and `delete_thread` now share one private `delete_discussion`
that checks thread ownership or parent moderation. On a document root the two checks coincide
today — the thread row's `user_id` is the root's sender — so this is not a permission change;
the point is that there is now one policy behind both doors, and if thread deletion ever
tightens (say, to require edit access once someone else has replied) the root delete follows
it for free. It does drop the channel-bot exemption from this path, which only ever applied to
channel parents.

**Channels keep the tombstone.** A channel root is one message in a conversation that carries
on without it: the replies are the conversation, not an accessory to the first message, there
is no anchor to clean up, and the timeline already renders the tombstone above the replies
deliberately. `delete_thread` has always rejected channel parents outright. Deleting a root
there could destroy a long thread from one stray click on a message the author regrets, which
is a much worse trade than the same click on a comment. So the split is on `is_discussion()`,
the same predicate that gates thread deletion.

**The separate Delete discussion control does not become redundant, because it is already
gone** — #6628 removed it and named this change as its follow-up, so there is no second
control to reconcile. The `DELETE /messages/{parent}/threads/{id}` endpoint stays, and not
only for symmetry: a root that was tombstoned before this change can no longer be deleted
through the message route (a tombstone is immutable), so the thread route is the only way to
clear the discussions

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/6789)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/create-delete-message-confirmation.test.tsx`
- `apps/web/src/lib/queries/messages/tests/mutations.test.tsx`

## Prior art

_not recorded_
