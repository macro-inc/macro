---
pr: 525
title: "fix(email-thread): reopen a reply that never learned its server draft as its own copy"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/queries/offline-reply.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-10-pr525-reopen-a-reply-that-never-learned-its-server-draft.md"
severity: user-facing
source: written
---

# fix(email-thread): reopen a reply that never learned its server draft as its own copy

[#525](https://github.com/macro-inc/macro-internal/pull/525).

## Symptom

A reply whose discard failed before the device learned the draft's server ID reopened as an ordinary draft, without its Retry discard. The same happened to a reply whose save was refused or of unknown outcome, and to one resumed with Retry: the reply showed the server's draft instead of the working copy and its banner.

## Root cause

A save can reach the server while its answer is lost, so the server holds a draft under an ID the working copy never learns. The thread view matches server drafts to working copies only by the IDs the copies know. #509 added a match for an unknown draft answering the same message, but only while a discard is pending. Once the copy left that state, nothing hid the server draft. The thread keeps the newest draft per replied-to message, and the server's draft, saved after the copy's last edit, won.

## Fix

`thread-source.ts`: a copy that isn't synced and has no server ID claims the drafts answering its message that no working copy knows. The thread then offers the copy, with its Retry or Retry discard when it waits on one. Once the copy learns its server ID, the existing ID match takes over. Another device's draft for the same message waits until then, which online is one save.

## How it was found

Found from the code while fixing #509, then reproduced in `offline-reply.test.ts`: a server draft newer than the copy took the reply. An independent review of the first version, which claimed only while the copy waited on a retry, found that pressing Retry ended the claim before the copy learned its ID. That handed the reply back to the server draft until the save answered.

## Prevention

`offline-reply.test.ts` opens a reply in each retry state, and in the state Retry leaves, against a newer server draft; each fails without the fix. The #509 withdraw test checks which draft the reply opens before and after the copy learns its server ID.

## Prior art

- [#509](https://github.com/macro-inc/macro-internal/pull/509) (`postmortems/2026/2026-12-10-pr509-keep-a-draft-deleted-mid-save-from-reopening.md`): the same unknown-ID draft, hidden only while a discard is pending. This extends its match to every copy that hasn't learned its server ID.
- [#11419](https://github.com/macro-inc/macro/pull/11419) (`postmortems/2026/2026-11-19-pr11419-keep-sent-replies-out-of-the-draft-editor-after.md`): a working copy and a server item under different IDs went unmatched in `thread-source.ts`, so the thread showed the wrong one.
- [#10253](https://github.com/macro-inc/macro/pull/10253) (`postmortems/2026/2026-11-10-pr10253-stop-false-draft-sync-failures-and-failed-follow.md`): introduced the retry states (`unconfirmed`, `delete-failed`) whose banner this keeps reachable.
