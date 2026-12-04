---
pr: 13215
title: "fix(agent-sessions): render GitHub notification cards like PR comments"
date: 2026-12-03
area: "agent-sessions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/CursorSystemNotification.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/CursorSystemNotification.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/system-notification-coderabbit.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/system-notification.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/system-notification.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/system-notification.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): render GitHub notification cards like PR comments

[#13215](https://github.com/macro-inc/macro/pull/13215), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A GitHub pull request comment delivered to an agent session as a Cursor event card showed as escaped raw HTML with `name: value` chips, while the PR block renders the same comment cleanly.

## Fix

The card decodes Cursor's XML-escaped body and renders a GitHub body through `normalizeGithubMarkdown` and `StaticMarkdown` like the PR block, collapsing one more than 60px past 240px behind Show more. `pr` becomes a `#N` chip, `commentUrl` an Open link, and `sender` is named in the header (as the PR block names a comment's author) instead of raw chips.

## How it was found

_not recorded_

## Prevention

- New backend-free browser test `system-notification.browser.e2e.ts` (desktop and phone) over the real CodeRabbit comment as Cursor delivers it, plus a long review comment and a CI result: no escaped text or HTML comments, `<details>` rendered and opening in place, sender and `#13199` chip shown, no bookkeeping chips, a long body collapsed then expanded and collapsed again, no sideways scroll, and the one-line CI card unchanged. It fails on main and passes here.
- Unit tests for decoding, labels, chips, the status word and plain-text non-GitHub bodies (`CursorSystemNotification.test.tsx`).
- `bun run type-check` and `just check` pass.
- Non-GitHub bodies (Slack, Linear, timers) stay decoded plain text: Slack's mrkdwn is not markdown.

Before (main):



After, desktop (the CodeRabbit comment whole, a long review collapsed, the CI card unchanged):



The long review expanded:



After, phone (CodeRabbit comment collapsed; long review collapsed and expanded):

## Prior art

_not recorded_
