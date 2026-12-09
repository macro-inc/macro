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
source: enriched
---

# fix: new soup item on create

[#1372](https://github.com/macro-inc/macro/pull/1372), merged 2026-02-06.

## Symptom

A newly created item could be missing from the existing Soup list.

## Root cause

The tracking path could update the viewed timestamp for a cached item, but could not refresh the list when the item was absent.

## Fix

The tracking path invalidates the Soup query when it cannot find the item in cache. The change also standardizes the last-interaction timestamp to milliseconds and consolidates markdown creation in `createMarkdownFile`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
