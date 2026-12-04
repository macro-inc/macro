---
pr: 6884
title: "fix(md): navigate an open document when a comment mention is clicked"
date: 2026-09-23
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "apps/web/src/lib/core/component/ParamsProvider.test.tsx"
  - "apps/web/src/lib/core/component/ParamsProvider.tsx"
  - "apps/web/src/lib/core/orchestrator.test.tsx"
  - "apps/web/src/lib/core/orchestrator.tsx"
severity: user-facing
source: backfilled
---

# fix(md): navigate an open document when a comment mention is clicked

[#6884](https://github.com/macro-inc/macro/pull/6884), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

`/app/md/<id>` now redirects to the drive entity detail view, which renders the document through `MarkdownDetail` without a block container. Nothing registered a block handle for it. `openDocument` found the open view and activated it. It then called `getBlockHandle(id)`, which waited out its 10s timeout and returned nothing, so `goToLocationFromParams` never ran. This happens whether the chip is in the document's own Discussion or in another split, such as an agent session.

## Fix

- `BlockOrchestrator.registerBlockHandle(type, id)` registers a handle for block content mounted outside a block container. The handle is removed when the calling owner is disposed. It returns `undefined` if another block already holds the id, so a real block mount is never overwritten.
- `MarkdownDetail` creates its `MarkdownDocumentState` itself, registers an `md` handle, and exposes `goToLocationFromParams` as `state.params.navigate`. That is the same method the md block adapter registers. Any caller that navigates through the orchestrator can now reach a document open in a detail view: mention chips, notification navigation and `DocumentPreview`.
- `MessageCommentsProvider` used to latch comment navigation on the `comment_id` value, so a second click on a link to the same comment was ignored. It now counts navigations instead. A new `useParamNavigationCount` in `ParamsProvider` counts every `goToLocationFromParams` call that names a param, repeats included. A navigation counts when that number goes up, or when the URL value changes before any link has navigated the document. Two cases still don't count: a settling link query, and the URL's `comment_id` reappearing after a navigation that cleared it. Neither can pull focus away.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/ParamsProvider.test.tsx`
- `apps/web/src/lib/core/orchestrator.test.tsx`

## Prior art

_not recorded_
