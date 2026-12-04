---
pr: 8757
title: "fix(mentions): open a deleted or inaccessible chip's card on click and tap, worded for its item"
date: 2026-10-24
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AccessErrorViews/Unauthorized.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.test.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.tsx"
  - "apps/web/src/lib/core/component/TopBar/linkShare.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(mentions): open a deleted or inaccessible chip's card on click and tap, worded for its item

[#8757](https://github.com/macro-inc/macro/pull/8757), merged 2026-10-24.

## Symptom

Deleted or inaccessible mention chips could show generic file copy or do nothing when tapped on mobile.

## Root cause

`DocumentMention.tsx` handled the unavailable-card action only for a special calendar case. Shared preview errors described every entity as a file.

## Fix

Mention clicks and taps open the unavailable item card when the preview reports deletion or access failure. `DocumentPreview.tsx` uses the entity's noun in the error copy.

## How it was found

_not recorded_

## Prevention

The calendar and unavailable mention suites under `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test` exercise the interactions.

## Prior art

- [#8751](https://github.com/macro-inc/macro/pull/8751): gave deleted calendar chips the same click and tap behavior.
