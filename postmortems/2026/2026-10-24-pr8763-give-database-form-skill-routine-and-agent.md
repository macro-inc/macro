---
pr: 8763
title: "fix(mentions): give database, form, skill, routine and agent session chips the unavailable card"
date: 2026-10-24
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/DocumentPreview.test.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.tsx"
  - "apps/web/src/lib/queries/preview/failed-read.ts"
  - "apps/web/src/lib/queries/preview/fetchers.ts"
  - "apps/web/src/lib/queries/preview/index.ts"
  - "apps/web/src/lib/queries/preview/tests/failed-read.test.ts"
  - "apps/web/src/lib/queries/preview/tests/routine-fetcher.test.ts"
  - "apps/web/src/lib/queries/storage/system-skills.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(mentions): give database, form, skill, routine and agent session chips the unavailable card

[#8763](https://github.com/macro-inc/macro/pull/8763), merged 2026-10-24.

## Symptom

Unavailable database, form, routine, and agent session chips could give vague status or
do nothing on activation. A deleted skill's card identified it as a document.

## Root cause

These chip paths did not share the deleted and no-access presentation used by document,
channel, and calendar mentions.

## Fix

`DocumentMention.tsx` adds an `UnavailableMention` path for database, form, and routine
items. `AgentSessionMention.tsx` and `DocumentPreview.tsx` show type-specific
unavailable previews on click or touch.
`apps/web/src/lib/queries/preview/failed-read.ts` classifies failed reads.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/DocumentPreview.test.tsx` and the decorator
`browser-test/unavailable-mention.browser.e2e.ts` cover state presentation and
activation. `apps/web/src/lib/queries/preview/tests/` adds failed-read and
routine-fetcher coverage.

## Prior art

- [#8757](https://github.com/macro-inc/macro/pull/8757): Adds deleted and no-access previews for document, channel, and calendar chips.
- [#8751](https://github.com/macro-inc/macro/pull/8751): Adds type-specific deleted event wording.
