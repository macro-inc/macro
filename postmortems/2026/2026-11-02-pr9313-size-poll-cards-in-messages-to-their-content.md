---
pr: 9313
title: "fix(forms): size poll cards in messages to their content"
date: 2026-11-02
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
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.tsx"
  - "docs/agent-guide/forms.md"
severity: user-facing
source: backfilled
---

# fix(forms): size poll cards in messages to their content

[#9313](https://github.com/macro-inc/macro/pull/9313), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

A poll card posted in a channel message was cut off. `DocumentCard` pinned the card to a height estimated from the poll's option count, and its body scrolled inside that box. When the question or an option wrapped, the content grew taller than the estimate. Depending on scroll position, the card then hid either the "Poll" row or the "N votes · one vote each / Responses" footer.

Macro tasks:
- MACRO-4514

## Fix

```
before: card height = f(optionCount)   body overflow-y: auto  → clipped
after:  card min-height = f(optionCount), height: auto, no inner scroll → grows to fit
```

The option-count estimate still reserves space before the form's data loads. It is now a floor, not a fixed height. It equals a one-line poll exactly, so nothing jumps on load, and wrapped text only grows the card.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-form/core/poll-card-layout.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/poll-card.tsx`

## Prior art

_not recorded_
