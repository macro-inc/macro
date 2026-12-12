---
pr: 1140
title: "fix(pdf): post comments from the Send button and on phones"
date: 2026-12-12
area: "pdf"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pdf/component/Block.tsx"
  - "apps/web/src/features/block-pdf/component/CommentThreadDrawer.tsx"
  - "apps/web/src/features/block-pdf/component/Document.tsx"
  - "apps/web/src/features/block-pdf/component/PageOverlay.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.test.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.tsx"
  - "apps/web/src/features/block-pdf/component/RightMarginLayout.tsx"
  - "apps/web/src/features/block-pdf/context/pdf-comments-context.tsx"
  - "apps/web/src/features/block-pdf/store/comments/commentEffect.ts"
  - "apps/web/src/features/block-pdf/store/comments/commentOperations.ts"
  - "apps/web/src/features/block-pdf/store/comments/threadContext.ts"
  - "apps/web/src/features/block-pdf/util/comment-thread-clicks.test.ts"
  - "apps/web/src/features/block-pdf/util/comment-thread-clicks.ts"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/lib/i18n/locales/en/mobile.ts"
  - "postmortems/2026/2026-12-12-pr1140-post-comments-from-the-send-button-and-on-phones.md"
severity: user-facing
source: written
---

# fix(pdf): post comments from the Send button and on phones

[#1140](https://github.com/macro-inc/macro-internal/pull/1140).

## Symptom

On a phone, posting a comment on a PDF always failed: the draft vanished on
Send and the console logged "Unable to comment". The new-comment composer also
opened mostly off screen to the right at 390 px, with its Send button around
x=451. On desktop the same happened when Send was clicked; pressing Enter
worked, which is why desktop reports were rare.

## Root cause

Two native `click` listeners in `PageOverlay.tsx` reset the active thread on
every click: the page's handler (through `resetUserHighlights()`) and the
viewer root's `resetMode`. The margin cards render inside those elements, and
a native listener on an ancestor runs before Solid's delegated `onClick`,
which listens on the document. Clicking Send therefore cleared the active
thread first; `useDeleteNewCommentEffect` deleted the draft because the active
thread was no longer a draft, and `createComment` then found no draft to post.
CDP breakpoints on `clearActiveThread` with source-mapped stacks showed both
listeners firing before the Send handler.

The off-screen composer came from `RightMarginLayout`, which places cards
outside the page's right edge. That fits a desktop margin; on a phone the
viewer has no room there.

## Fix

Both listeners wrap only their thread reset in `skipCommentThreadClicks`, so a
click inside a card (`[data-comment-thread]`) keeps the active thread and the
rest of each listener (cancelling placement, closing definition popups) still
runs.

On touch, the entries (`Block.tsx`, `PdfDetail.tsx`) pass
`commentPresentation="drawer"` and `PdfDocument` renders `CommentThreadDrawer`
instead of the margin cards, matching the Markdown comment drawer: a bottom
sheet with the active thread or the new-comment composer, half height for a
saved thread, dismissed by a tap outside or Back (which discards an unsent
draft). The drawer keys its thread by `threadId`, as the margin's `Key` does,
because the comment layout rebuilds every root object when any comment
changes. After posting, `useCreateMessageComment` activates the new thread and
deletes the draft in one batch, so the drawer moves from the draft to the
posted thread without closing.

## How it was found

Found while verifying [#1114](https://github.com/macro-inc/macro-internal/pull/1114)
on a phone: every post failed. Reproduced on dev with a throwaway PDF at
390 px with touch emulation and on desktop with a real mouse click on Send,
then traced with CDP breakpoints.

## Prevention

`comment-thread-clicks.test.ts` builds the same nesting (viewer root, page,
card, Send), attaches native listeners on the page and root and a
document-level handler standing in for Solid's delegation, and checks that the
draft is still there when Send's handler runs, that the rest of each listener
still runs, and that a click on the page itself still resets. Without the
guard it fails with `expected false to be true`.

## Prior art

- [2026-09-23 pr6863](2026-09-23-pr6863-stop-draft-comment-flashing-when-dismissed-by.md):
  a Markdown draft comment flashed when an outside click dismissed it; the
  same draft-deletion effect reacting to the active thread.
- [2026-09-21 pr6703](2026-09-21-pr6703-render-document-comments-without-block-context.md):
  `Thread` takes its document type from `CommentsContext`, which lets the PDF
  drawer reuse `ThreadBody`.
- [2026-12-04 pr13599](2026-12-04-pr13599-open-comment-links-and-notifications-at-the-comment-on-a-phone.md)
  and [2026-12-04 pr13723](2026-12-04-pr13723-land-a-phone-comment-link-once-its-sheet-has-opened.md):
  the Markdown phone comment drawer and its open timing, the precedent this
  drawer follows.
- [2026-12-04 pr13766](2026-12-04-pr13766-start-a-pdfs-toolbar-below-the-touch-header.md)
  and [2026-12-04 pr13749](2026-12-04-pr13749-keep-the-pdfs-find-bar-below-a-phones-top-bar.md):
  earlier PDF touch layout fixes.
- [2026-12-11 pr1114](2026-12-11-pr1114-keep-the-scroll-position-when-a-comment-is-added.md):
  the same comment flow; its phone check surfaced this bug.
- #6121 (7faf3da7298) added the Markdown phone comment drawer without a PDF
  counterpart; #6872 (c77f883c75b) moved PDF comments to the message API.
