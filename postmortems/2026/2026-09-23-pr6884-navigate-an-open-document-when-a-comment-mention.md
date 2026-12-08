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
source: enriched
---

# fix(md): navigate an open document when a comment mention is clicked

[#6884](https://github.com/macro-inc/macro/pull/6884), merged 2026-09-23.

## Symptom

Clicking a comment mention in an already open markdown document did not scroll or highlight the comment.

## Root cause

Drive `MarkdownDetail` did not register a block handle. `openDocument` activated the view but could not dispatch `goToLocationFromParams`.

## Fix

Register a markdown handle in `MarkdownDetail.tsx` and expose the registration through the orchestrator. Use `useParamNavigationCount` in `MessageCommentsProvider.tsx` so imperative navigation can retarget the same comment.

## How it was found

_not recorded_

## Prevention

`ParamsProvider.test.tsx` verifies that the navigation count changes for explicitly named parameters.

## Prior art

- [#5344](https://github.com/macro-inc/macro/pull/5344): added per-parameter navigation reactivity used by comment targeting.
