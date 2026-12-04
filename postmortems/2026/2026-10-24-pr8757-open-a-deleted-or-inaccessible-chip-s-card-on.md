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
source: backfilled
---

# fix(mentions): open a deleted or inaccessible chip's card on click and tap, worded for its item

[#8757](https://github.com/macro-inc/macro/pull/8757), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

#8751 gave a deleted calendar chip its card on click and a sheet on a phone tap. Every other unavailable chip still behaved the old way: a deleted document's or channel's chip showed a hover card on desktop that said "Whoops! It doesn't look like a file exists at this link." and did nothing when tapped on a phone, and a calendar mention the viewer can't open said "You don't have access to this file".

## Fix

- **Behavior** (`DocumentMention.tsx`): any chip whose preview reports the item gone (`Deleted`) or out of reach (`No Access`) now behaves like #8751's deleted calendar chip, which is also how a channel-shared meeting the viewer doesn't hold already behaves. A click keeps its card open (Enter on a selected chip does the same), and a touch tap opens the card as the Preview sheet. The one-minute grace for a just-created mention is unchanged: it still opens its item.
- **Wording** (`DocumentPreview.tsx`, `NotFound`, `Unauthorized`): the card names the item through the existing item-type noun helper.
  - "This document was deleted or doesn't exist."
  - "This channel was deleted or doesn't exist."
  - "You don't have access to this event"
  - A deleted or cancelled meeting keeps "This event was deleted or cancelled.".
  - `Unauthorized` takes an optional `noun`. Route-level views keep "file".
- **Noun helper** (`getShareItemNoun` in `TopBar/linkShare.ts`): it becomes an exhaustive `match` instead of a `switch` with a `default`. It now names the item types it used to print raw: event, company, contact, message, thread, item. The share modal's copy for those types improves as a side effect; existing nouns are unchanged.
- **Tests**: the backend-free browser fixture from #8751 becomes `decorator/browser-test/unavailable-mention`. It covers a deleted event, a deleted document, a deleted channel and a calendar mention without access, with a desktop click and a phone tap for each. Unit tests cover the worded cards.
- **Docs**: `docs/agent-guide/documents.md` (Reference hover previews) and `docs/agent-guide/calendar.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/DocumentPreview.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/calendar-mention.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/unavailable-mention.tsx`

## Prior art

_not recorded_
