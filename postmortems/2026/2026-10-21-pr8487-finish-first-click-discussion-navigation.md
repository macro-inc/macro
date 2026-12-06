---
pr: 8487
title: "fix(comments): finish first-click discussion navigation"
date: 2026-10-21
area: "comments"
crates:
  - "web"
paths:
  - "CLAUDE.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.test.tsx"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/lib/core/messages/EntityConversation.test.tsx"
  - "apps/web/src/lib/core/messages/EntityDiscussion.tsx"
  - "apps/web/src/lib/core/messages/browser-test/comment-navigation.browser.e2e.ts"
  - "apps/web/src/lib/core/messages/browser-test/fixture.ts"
  - "apps/web/src/lib/core/messages/browser-test/index.html"
  - "apps/web/src/lib/core/messages/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/messages/browser-test/vite.config.ts"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.test.ts"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(comments): finish first-click discussion navigation

[#8487](https://github.com/macro-inc/macro/pull/8487), merged 2026-10-21.

## Symptom

The first click on a Home comment link could stop midway through a long Markdown document.

## Root cause

Discussion navigation was consumed as soon as the target message rendered, even while the editor layout could interrupt the scroll.

## Fix

Wait for the editor to be ready and recover interrupted scrolling until the target is visible. Bound the wait and release pending navigation on user input.

## How it was found

A synthetic browser reproduction triggered a layout change during the comment jump.

## Prevention

Cover readiness and cancellation in `DocumentDiscussion.test.tsx` and `scroll-to-rendered-target.test.ts`, plus desktop and touch cases in `comment-navigation.browser.e2e.ts`.

## Prior art

None found.
