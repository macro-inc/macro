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
source: backfilled
---

# fix(composer): space composer paragraphs like the message they send

[#9107](https://github.com/macro-inc/macro/pull/9107), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Chat input line breaks were not WYSIWYG. Typing `Line 1`, Shift+Enter, `Line 2`
showed the two lines directly under each other in the composer, but the sent
message rendered them a paragraph apart.

Shift+Enter inserts a paragraph break, which is what we want; the composer was
the one lying about it. `ComposerEditor` zeroed the markdown theme's paragraph
margins, so a draft showed its paragraphs tight while the message renderer gave
the same markdown its normal spacing. Measured in the new browser check: 25px
between draft lines, 40px between the message's.

[The same three lines in the composer and in the message they send, before and after](https://cursor.com/agents/bc-2dac9189-4f81-45c9-9e13-fff9610483d9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcomposer-spacing.png)

## Fix

- `ComposerEditor` keeps the theme's paragraph margins and drops only the
  draft's first and last margins, which the compact single-row layout measures.
  Empty and single-paragraph composers are pixel-identical to before; only
  multi-paragraph drafts change.
- The Agents composer (`features/agents-view/components/ChatComposer.tsx`) had
  the same override, on all devices, and gets the same treatment. Its session
  transcript renders prompts with `channelTheme`, the same paragraph spacing.
- New backend-free browser regression beside the existing draft and send ones:
  it sends a draft into the renderer channel messages use and compares the
  message's line spacing with the draft's. It fails on `main` by 15px.
- Docs: the channels agent guide, `apps/web/AGENTS.md` (the convention and the
  browser-check list), and the browser-test README.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/spacing.browser.e2e.ts`
- `apps/web/src/features/channel/Input/browser-test/spacing.html`
- `apps/web/src/features/channel/Input/browser-test/spacing.tsx`

## Prior art

_not recorded_
