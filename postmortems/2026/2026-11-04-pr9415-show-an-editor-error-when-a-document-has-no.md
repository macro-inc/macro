---
pr: 9415
title: "fix(markdown): show an editor error when a document has no initial state"
date: 2026-11-04
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
severity: user-facing
source: backfilled
---

# fix(markdown): show an editor error when a document has no initial state

[#9415](https://github.com/macro-inc/macro/pull/9415), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

When the sync manager produced no initial state, the collaborative editor returned without becoming ready, so the document skeleton stayed up forever.

## Fix

- `CollabProvider` reports `MarkdownEditorErrors.EMPTY_SOURCE` there, which the editor already renders as "No document content could be found."
- `FileDetail.test.tsx` covers late document resources with `main`'s `FileDetailLoadGate` `dispose`: a sync source returned after its view is disposed, and one returned after access was revoked, are each released once, and a later grant reloads.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/components/FileDetail.test.tsx`

## Prior art

_not recorded_
