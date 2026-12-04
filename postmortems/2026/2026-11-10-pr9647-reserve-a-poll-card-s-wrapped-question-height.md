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
source: enriched
---

# fix(forms): reserve a poll card's wrapped question height before it loads

[#9647](https://github.com/macro-inc/macro/pull/9647), merged 2026-11-10.

## Symptom

A poll card's wrapped question could shift channel history when the preview finished loading.

## Root cause

The placeholder sized the entire card by option count using a one-line question assumption.

## Fix

Render the actual question header while loading so it wraps at the final width. Reserve only the body using `pollBodyHeight`.

## How it was found

_not recorded_

## Prevention

Updated `poll-card-layout.test.ts` and `DocumentCard.test.tsx`.

## Prior art

- [#9313](https://github.com/macro-inc/macro/pull/9313): Introduced poll card sizing based on its content and option count.
