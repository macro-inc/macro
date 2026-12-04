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
source: backfilled
---

# fix(comments): finish first-click discussion navigation

[#8487](https://github.com/macro-inc/macro/pull/8487), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

The first click on a Home comment link can stop partway down a long document; clicking again reaches the comment. Discussion navigation was consumed as soon as the message rendered, even while the editor was still laying out and could interrupt the smooth scroll.

## Fix

- Wait for markdown editor readiness before starting the comment jump, and recover interrupted scrolling until the target is visible.
- Bound editor-readiness waits to ten seconds. Release pending jumps on pointer input (including scrollbar dragging), wheel/touch/keyboard input, timeout, or successful arrival; preserve them across temporary loading interruptions.
- Add desktop and 390px touch browser regressions, cover readiness and cancellation, and update the navigation guides.

Synthetic Chromium reproduction using the original and fixed scrolling helpers under the same loading reflow:

| Before | After |
| --- | --- |
|  |  |

[Open the before/after proof](https://gab-dev.tail90e751.ts.net/comment-navigation-8487/). These public images contain only synthetic fixture content.

<details><summary>Proof hosting</summary>

Public: https://gab-dev.tail90e751.ts.net/comment-navigation-8487/

Tailnet: http://gab-dev.tail90e751.ts.net:8722/index.html

Port: 8722. Stop with `tailserve stop 8722` or remove public access with `tailserve unpublish 8722`.

</details>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/DocumentDiscussion.test.tsx`
- `apps/web/src/lib/core/messages/EntityConversation.test.tsx`
- `apps/web/src/lib/core/messages/browser-test/comment-navigation.browser.e2e.ts`
- `apps/web/src/lib/core/messages/browser-test/fixture.ts`
- `apps/web/src/lib/core/messages/browser-test/index.html`
- `apps/web/src/lib/core/messages/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/messages/browser-test/vite.config.ts`
- `apps/web/src/lib/core/messages/scroll-to-rendered-target.test.ts`

## Prior art

_not recorded_
