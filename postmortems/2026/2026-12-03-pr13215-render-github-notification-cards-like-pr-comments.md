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
source: enriched
---

# fix(agent-sessions): render GitHub notification cards like PR comments

[#13215](https://github.com/macro-inc/macro/pull/13215), merged 2026-12-03.

## Symptom

A GitHub pull request comment delivered to an agent session could show escaped HTML,
generic metadata chips, and a duplicated pull-request label.

## Root cause

 `CursorSystemNotification` decoded attributes but rendered the escaped body as a plain
paragraph. It also used generic rendering for several GitHub metadata fields.

## Fix

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/CursorSystemNotification.tsx`
decodes the body and renders GitHub comments with normalized markdown. It adds collapse
for long comments and displays the sender, pull request, and comment link as dedicated
elements.

## How it was found

The folded notification log contained an escaped GitHub comment that the transcript
rendered literally.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/CursorSystemNotification.test.tsx`
covers decoding and metadata rendering.
`browser-test/system-notification.browser.e2e.ts` covers real comment markup and
long-body behavior on desktop and phone.

## Prior art

None found.
