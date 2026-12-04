---
pr: 8751
title: "fix(calendar): show a deleted event's chip as a deleted event on desktop and phone"
date: 2026-10-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AccessErrorViews/NotFound.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.test.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/playwright.config.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): show a deleted event's chip as a deleted event on desktop and phone

[#8751](https://github.com/macro-inc/macro/pull/8751), merged 2026-10-24.

## Symptom

Deleted calendar chips showed a generic missing-file card on desktop and did nothing when tapped on a phone.

## Root cause

`DocumentMention` did not route deleted events to the calendar chip's card-only interaction, and `NotFound` had fixed file-oriented text.

## Fix

Keep the deleted event card open on desktop and open its sheet on touch in `DocumentMention.tsx`. Pass event-specific wording through `DocumentPreview.tsx` to `NotFound.tsx`.

## How it was found

_not recorded_

## Prevention

`DocumentPreview.test.tsx` checks the deleted-event text. `calendar-mention.browser.e2e.ts` covers click and tap behavior.

## Prior art

None found.
