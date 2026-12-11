---
pr: 1114
title: "fix(pdf): keep the scroll position when a comment is added"
date: 2026-12-11
area: "pdf"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pdf/primitives/pdf-annotations.ts"
  - "apps/web/src/features/block-pdf/primitives/pdf-annotations.test.ts"
  - "postmortems/2026/2026-12-11-pr1114-keep-the-scroll-position-when-a-comment-is-added.md"
severity: user-facing
source: written
---

# fix(pdf): keep the scroll position when a comment is added

[#1114](https://github.com/macro-inc/macro-internal/pull/1114).

## Symptom

Posting a comment on a page deep in a PDF jumped the viewer back to page 1 for
a moment. It then smooth-scrolled down and stopped about a page short, with the
new pin at the bottom edge. Resolving a thread did the same, and on a phone the
view stayed at a blank top page.

## Root cause

`createPdfAnnotations` exposed its anchors as `anchors: () => anchorsResource()`.
The comment memos (`freeComments.ts`, `permissions.ts`) read it, and a resource
read from a memo registers with the nearest `<Suspense>` while the resource is
refreshing. After a post, `useCreateFreeMessageComment` calls
`refetchAnchors()`, and the websocket `message_update` for the new root (or a
resolve) refetches again. Each refetch re-suspended the boundary above the PDF
view: Solid detached the viewer's DOM for the length of the request and
re-inserted the same scroll container at `scrollTop` 0. The thread scroll
(`scrollIntoView` with `block: 'nearest'`) then pulled it partway back down. On
dev, the detach started 10 ms after the anchors GET and lasted until both GETs
returned.

## Fix

The accessor reads `anchorsResource.latest`. Once the anchors have loaded,
`latest` returns the current value without registering with Suspense, so a
refetch keeps the viewer mounted and its scroll intact. The first load still
calls `read()` and suspends as before. A new document still gets new
annotations, because `PdfDocument` keys the provider on `documentId`.

## How it was found

A screen recording from a user report. Reproduced on dev with a 16-page
throwaway PDF: a DOM recorder showed the `.pdfViewerContainer` removed and
re-added after Enter. Delaying the anchors GET over CDP stretched the detach to
match the request, which pointed at the resource refetch.

## Prevention

`pdf-annotations.test.ts` renders a `<Suspense>` that reads `anchors()`, holds
a refetch open and checks that the boundary keeps showing its content (not the
fallback) until the new anchors arrive. It fails on the old accessor with
`expected 'loading' to be 'placeable-1'`.

## Prior art

- [2026-04-30 pr2986](2026-04-30-pr2986-toggle-causes-suspense-trigger.md):
  the same pattern, a context exposing a resource so readers re-suspended on
  update, fixed with `resource.latest`.
- [2026-10-20 pr8329](2026-10-20-pr8329-prevent-github-status-failures-from-refreshing.md):
  a mention read pending resource data and suspended its list.
- [2026-01-05 pr770](2026-01-05-pr770-email-scroll-jumping-suspense-issues-and-refactor.md):
  a mutation invalidated thread data, which triggered Suspense and made the
  email view jump.
- #6872 (c77f883c75b) routed PDF comments through the message API and added the
  explicit `refetchAnchors()` after each post, create and delete.
- #7194 (68fd4098b33), #13576 (33996410525), #13599 (de725c81807): PDF and
  comment location restore lives in several places; this fix keeps the view
  mounted rather than adding another restore.
