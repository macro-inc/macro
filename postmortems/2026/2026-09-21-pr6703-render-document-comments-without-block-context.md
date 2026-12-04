---
pr: 6703
title: "fix(web): render document comments without block context"
date: 2026-09-21
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentMargin.tsx"
  - "apps/web/src/features/block-pdf/component/RightMarginLayout.tsx"
  - "apps/web/src/lib/core/comments/Comment.tsx"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(web): render document comments without block context

[#6703](https://github.com/macro-inc/macro/pull/6703), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a document in Drive's detail pane and expanding an anchored comment could replace the document with “hook must be used within a Block component.” The shared comment thread still read block identity even though the detail surface no longer provides block context. Reproduced on dev with document `fa0b9fec-d337-45f0-b64f-3a404792eb13`; collapsed badges do not mount the failing thread. The unguarded reads were introduced in #6443 after #6513 added the document detail surface without block context.

Pass document type through the existing comments context from the markdown and PDF surfaces, and remove block hooks from thread rendering and legacy root/reply copy links. PDF comments retain their legacy renderer. Regression tests mount comments without a block provider and no longer mock the block hook, which previously hid the crash. The browser guide now covers expanding a comment in the detail pane.

Validation:
- Confirmed regression tests fail with the original block-context error before the fix.
- 40 focused tests pass across shared comments, markdown discussions, and PDF margin layout.
- TypeScript and `just check` pass.
- Verified the same document against the dev backend with the local frontend: expanded an anchored thread, saw its root and reply, and opened the reply composer without a document error or block-context exception.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/comments/Thread.test.tsx`

## Prior art

_not recorded_
