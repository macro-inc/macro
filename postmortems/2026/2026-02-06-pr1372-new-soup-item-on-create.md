---
pr: 1372
title: "fix: new soup item on create"
date: 2026-02-06
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/NewRoute.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/block-pdf/component/PDFPopup.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessage.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessageActionMenu.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/utils/snapshotMention.ts"
  - "js/app/packages/core/context/channels.ts"
  - "js/app/packages/core/internal/trackBlockOpened.ts"
  - "js/app/packages/core/user/types.ts"
  - "js/app/packages/core/util/create.ts"
  - "js/app/packages/core/util/dateSearch/dateParser.test.ts"
  - "js/app/packages/core/util/dateSearch/dateParser.ts"
  - "js/app/packages/core/util/freshSort.test.ts"
  - "js/app/packages/core/util/freshSort.ts"
  - "js/app/packages/core/util/md.ts"
  - "js/app/packages/macro-entity/src/index.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/queries/history/history.ts"
  - "js/app/packages/queries/sync/markdownText.ts"
  - "js/app/packages/service-clients/service-static-files/client.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
  - "js/app/packages/service-clients/service-storage/service.ts"
severity: user-facing
source: backfilled
---

# fix: new soup item on create

[#1372](https://github.com/macro-inc/macro/pull/1372), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

ideally we would optimistically update on the soup item on create, and failing that -- at least do the invalidation on the create hook. however, creating involves many code paths that live outside the comopnent tree, and trying to get those to take a query client without breaking is gonna be a lot of effort/refactoring. i wanna do this eventually, but for now the easiest way to fix is to invalidate the soup call directly in our track if it doesn't already exist, since we already have logic for optimistically updating the viewed at anyways. 

i also do some unrelated work that will make refactoring create easier:
- deprecate unrelated create markdown files 
- consolidate some create logic

i also noticed that the last ineraction timestamp was using seconds but all our other created/viewed timestamps are in ms so we should keep them as such

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/dateSearch/dateParser.test.ts`
- `js/app/packages/core/util/freshSort.test.ts`

## Prior art

_not recorded_
