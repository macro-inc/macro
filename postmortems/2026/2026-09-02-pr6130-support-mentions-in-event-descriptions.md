---
pr: 6130
title: "fix(calendar): support mentions in event descriptions"
date: 2026-09-02
area: "calendar"
crates:
  - "lexical-core"
  - "web"
paths:
  - "CLAUDE.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/util/prepareEmailBody.ts"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/utils/calendar-description.test.ts"
  - "apps/web/src/features/calendar/utils/calendar-description.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/pluginManager.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/convertDocumentMentionsToLinks.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/convertDocumentMentionsToLinks.ts"
  - "apps/web/src/lib/queries/storage/system-skills.test.tsx"
  - "apps/web/src/lib/queries/storage/system-skills.ts"
  - "packages/lexical-core/node-list.ts"
  - "packages/lexical-core/nodes/DocumentMentionNode.ts"
severity: user-facing
source: enriched
---

# fix(calendar): support mentions in event descriptions

[#6130](https://github.com/macro-inc/macro/pull/6130), merged 2026-09-02.

## Symptom

Calendar descriptions lacked mention support, and inserting a document mention could suspend and remount the calendar on a cold query.

## Root cause

The description used a textarea, and the mention-capable editor depended on a suspending system-skills read when adding a document mention.

## Fix

Use the email mention-capable editor for calendar descriptions and share the mention-to-link conversion in `prepareEmailBody.ts`. Produce email-compatible HTML and avoid the cold system-skills suspension.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
