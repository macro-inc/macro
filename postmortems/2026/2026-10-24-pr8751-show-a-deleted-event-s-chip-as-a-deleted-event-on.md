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
source: backfilled
---

# fix(calendar): show a deleted event's chip as a deleted event on desktop and phone

[#8751](https://github.com/macro-inc/macro/pull/8751), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

When a meeting mentioned in a channel is deleted or cancelled, its chip correctly reads `Deleted`. Opening it then went wrong: on desktop the card said "Whoops! It doesn't look like a file exists at this link." with a 404, and on a phone a tap did nothing at all.

## Fix

- A deleted calendar mention (the preview reports the event missing, and the mention is older than the one-minute grace a just-created mention gets) behaves like the other calendar chip with nothing to open, a channel-shared meeting the viewer doesn't hold: a click keeps its card open on desktop and a tap opens the same card as a sheet on touch (`DocumentMention.tsx`). Enter on a selected chip does the same.
- The card body is the same not-found view every deleted mention uses, with event wording: "This event was deleted or cancelled." (`NotFound` takes an optional `message`; `DocumentPreview.tsx` passes it for calendar mentions). The preview reports cancelled meetings as missing too, hence both words.
- A mention made in the last minute keeps its existing fallback: its preview can briefly miss a just-created event, so it still opens the calendar instead of reading as deleted. The recent flag used to be a memo over `Date.now()` that never recomputed, so a chip mounted in that minute stayed "recent" until it remounted; it now turns off with a one-shot timer when the minute ends.
- A backend-free Playwright fixture (`decorator/browser-test/calendar-mention`) mounts the mention with a deleted-event preview: a desktop click keeps the card open, Escape closes it, and a touch tap opens the sheet. Both fail on main.
- `docs/agent-guide/calendar.md` describes the deleted chip.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/DocumentPreview.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/playwright.config.ts`

## Prior art

_not recorded_
