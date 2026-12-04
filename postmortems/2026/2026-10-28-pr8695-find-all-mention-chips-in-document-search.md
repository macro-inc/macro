---
pr: 8695
title: "fix(md): find all mention chips in document search"
date: 2026-10-28
area: "md"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/calendar/utils/calendar-description.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/nodes/UserMentionNode.ts"
  - "packages/lexical-core/tests/internal-transformer-fallbacks.test.ts"
severity: user-facing
source: backfilled
---

# fix(md): find all mention chips in document search

[#8695](https://github.com/macro-inc/macro/pull/8695), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Cmd+F in a markdown document failed to find user mentions such as `@refs`. [#6298](https://github.com/macro-inc/macro/pull/6298) made document/task chips searchable and left `user-mention` on the find ignore list.

Reported in bug-reports: searching a document missed `@refs` next to a document mention.

MACRO-4046

## Fix

Find already indexes each node's `getTextContent()`. Mention chips are decorator nodes, so they were skipped by type. Removing `user-mention` from that ignore list makes every mention searchable the same way document mentions already were.

Highlighting maps match offsets onto any `data-*-mention` chip. Skill chips still shift past a leading `/` that is not in searchable text; user and group mentions already include `@`, so those offsets are used as-is. Replace skips any match that includes a mention chip so adjacent text is not deleted.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/calendar-description.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts`
- `packages/lexical-core/tests/internal-transformer-fallbacks.test.ts`

## Prior art

_not recorded_
