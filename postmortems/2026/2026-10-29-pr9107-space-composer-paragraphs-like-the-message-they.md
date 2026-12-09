---
pr: 9107
title: "fix(composer): space composer paragraphs like the message they send"
date: 2026-10-29
area: "composer"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/spacing.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/spacing.html"
  - "apps/web/src/features/channel/Input/browser-test/spacing.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/ComposerEditor.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(composer): space composer paragraphs like the message they send

[#9107](https://github.com/macro-inc/macro/pull/9107), merged 2026-10-29.

## Symptom

Multiple paragraphs looked closer together in the draft composer than in the sent message.

## Root cause

The composer removed the Markdown theme's paragraph margins, while rendered messages kept them.

## Fix

Keep internal paragraph margins in `ComposerEditor` and the Agents composer. Remove only the outer margins to preserve the compact layout.

## How it was found

A browser measurement showed 25 px between draft lines and 40 px between sent lines.

## Prevention

Add spacing parity coverage in `apps/web/src/features/channel/Input/browser-test/spacing.browser.e2e.ts`.

## Prior art

None found.
