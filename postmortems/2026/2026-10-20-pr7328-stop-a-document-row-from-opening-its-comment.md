---
pr: 7328
title: "fix(comments): stop a document row from opening its comment drawer on mobile"
date: 2026-10-20
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(comments): stop a document row from opening its comment drawer on mobile

[#7328](https://github.com/macro-inc/macro/pull/7328), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone, opening a document that has a comment arrived with the comment thread drawer covering the page — every time, not just the first.

A document row points at its newest comment notification until that notification is marked **done** ([#6917](https://github.com/macro-inc/macro/pull/6917)), so opening the document from Home, Inbox, or Files navigates to that comment. On desktop that opens a margin card beside the text, which is what the row's "B replied…" preview promises. On touch there is no margin: the same target opens `CommentThreadDrawer`, a sheet over the whole page. Because the notification stays non-done after it is read, every later open of that document reopened the same comment on top of it.

On touch, a tap on a document row now opens the document it names and leaves the thread closed. The anchored comment keeps its highlight in the text, tapping that text still offers **Show comment**, and opening the notification itself (notification stacks, push/deep links) still opens the thread. Desktop behavior is unchanged.

The first commit on this branch chased the opposite reading of the report and was reverted before this fix.

## How it was found

_not recorded_

## Prevention

Local stack, Chromium with iPhone 13 emulation (`pointer: coarse`). Set up a real notification: a second user replied to an anchored comment on the first user's document, and the resulting `replied_to_document_comment_thread` notification was already in state `seen`.

| Before — open from Home/Files | After — open from Home/Files |
| --- | --- |
| [Mobile document open before the fix: the comment thread drawer covers the document](https://cursor.com/agents/bc-0409a09c-293e-4a9e-ae8b-b73af24623f1/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-doc-open-before.png) | [Mobile document open after the fix: the document opens with the comment highlight, no drawer](https://cursor.com/agents/bc-0409a09c-293e-4a9e-ae8b-b73af24623f1/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-doc-open-after.png) |

The comment stays one tap away — tapping the highlighted text offers `Show comment`, which opens the drawer:

[Mobile drawer opened by tapping the highlighted text and choosing Show comment](https://cursor.com/agents/bc-0409a09c-293e-4a9e-ae8b-b73af24623f1/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-show-comment.png)

- Mobile: repeated opens from both Home and Files now open the document plainly (previously the drawer opened on every attempt, from both lists).
- Mobile: the Inbox row for the comment also opens the document rather than the drawer.
- Desktop: clicking the Home comment row still opens `/app/home/md/<id>?s0.drive.commentId=…` with the margin card open and the replied message highlighted.
- `bun run type-check`, `just check`, and `bunx vitest run src/features/next-soup src/features/home src/features/notifications src/features/entity src/components/app` (1406 tests) pass. The new touch case in `getDocumentCommentTarget` fails without the fix.

The app agent guide's comments section now describes the touch behavior and how to verify it.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-0409a09c-293e-4a9e-ae8b-b73af24623f1?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0409a09c-293e-4a9e-ae8b-b73af24623f1&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
