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
source: enriched
---

# fix(markdown): show an editor error when a document has no initial state

[#9415](https://github.com/macro-inc/macro/pull/9415), merged 2026-11-04.

## Symptom

A collaborative document with no initial state stayed on the loading skeleton.

## Root cause

In `CollabProvider.tsx`, the no-state branch returned without setting readiness or an editor error.

## Fix

The branch reports `MarkdownEditorErrors.EMPTY_SOURCE`. The editor can then show its existing missing-content message.

## How it was found

_not recorded_

## Prevention

`features/drive-view/components/FileDetail.test.tsx` checks release of late sync sources after disposal or access revocation.

## Prior art

None found.
