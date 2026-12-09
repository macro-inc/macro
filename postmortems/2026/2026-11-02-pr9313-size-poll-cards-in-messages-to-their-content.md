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
source: enriched
---

# fix(forms): size poll cards in messages to their content

[#9313](https://github.com/macro-inc/macro/pull/9313), merged 2026-11-02.

## Symptom

Poll cards in channel messages clipped the header or vote footer when a question or option wrapped.

## Root cause

`DocumentCard` fixed the height to the option-count estimate and made the body scroll within that box.

## Fix

Use the estimate from `poll-card-layout.ts` as a minimum height in `DocumentCard.tsx`. Let the loaded poll grow with wrapped content and remove inner scrolling.

## How it was found

_not recorded_

## Prevention

`poll-card-layout.test.ts`, `DocumentCard.test.tsx`, and `poll-card.browser.e2e.ts` cover reserved space and content fit.

## Prior art

None found.
