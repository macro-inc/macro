---
pr: 9647
title: "fix(forms): reserve a poll card's wrapped question height before it loads"
date: 2026-11-10
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/core/poll-card-layout.test.ts"
  - "apps/web/src/features/block-form/core/poll-card-layout.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.tsx"
severity: user-facing
source: backfilled
---

# fix(forms): reserve a poll card's wrapped question height before it loads

[#9647](https://github.com/macro-inc/macro/pull/9647), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

A poll card in a channel reserved its height from the option count alone, sized for a one-line question. A wrapping question grew the card once its preview loaded, shifting channel history under a reader who had scrolled up (#9313 follow-up).

## Fix

- While loading, the poll card draws its real header (icon, question, owner line, menu button) from the card's name already in the message, so the question wraps exactly as the loaded card does.
- `pollBodyHeight` reserves only the body (Poll row, one-line choices, votes footer) and stays as the body's `min-height` after load.
- The header row is one component shared by the loading and loaded cards.
- The backend-free poll-card regression loads the preview and the form in separate steps and requires a fixed card height through both, on desktop and phone, including a wrapping question. On main it fails: the long-question card grows 64px (desktop) / 104px (phone).

Choices truncate to one line and the footer is fixed, so the question is the only text that wraps; anonymous/closed notes come from form state the message doesn't carry and still add their line on load.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-form/core/poll-card-layout.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.tsx`

## Prior art

_not recorded_
