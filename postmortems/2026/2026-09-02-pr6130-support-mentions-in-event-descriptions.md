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
source: backfilled
---

# fix(calendar): support mentions in event descriptions

[#6130](https://github.com/macro-inc/macro/pull/6130), merged 2026-09-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- replace the calendar description textarea with the same mention-capable editor used by email
- expose email’s full mention source set in calendar descriptions: people, documents/agents/tasks, channels, companies, emails, and dates
- export all mentions as email-compatible HTML, converting document-like entities into portable Macro links without adding people as guests
- avoid a cold system-skills query read suspending and remounting the calendar when a document mention is inserted
- share the mention-to-link conversion with email to keep both paths consistent

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/calendar-description.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/utils.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/utils/convertDocumentMentionsToLinks.test.ts`
- `apps/web/src/lib/queries/storage/system-skills.test.tsx`

## Prior art

_not recorded_
