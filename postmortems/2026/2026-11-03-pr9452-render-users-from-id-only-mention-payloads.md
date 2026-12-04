---
pr: 9452
title: "fix(mentions): render users from id-only mention payloads"
date: 2026-11-03
area: "mentions"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/user-mentions.browser.e2e.ts"
  - "docs/agent-guide/channels.md"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/tests/internal-transformer-fallbacks.test.ts"
  - "packages/lexical-core/transformers/mentions.ts"
severity: user-facing
source: backfilled
---

# fix(mentions): render users from id-only mention payloads

[#9452](https://github.com/macro-inc/macro/pull/9452), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

User mentions containing only a user ID rendered as “Unknown User” because Markdown import required an email before the existing renderer could resolve the name.

Task: [MACRO-4630](https://macro.com/app/task/01a1a296-e4b9-747c-ba72-defaee6f27c2)

Session: [Agent session](https://macro.com/app/agent/4fe41e42-a8d7-5727-88cb-584de6b9f4a2)

## Fix

- Derive missing email metadata from human user IDs and preserve the existing name lookup and email fallback.
- Reject invalid identities and keep an unknown label for nonhuman IDs without usable metadata.
- Cover ID-only mentions, lookup failures, and editor save/reopen; document the supported payload.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/README.md`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/links.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test/user-mentions.browser.e2e.ts`
- `packages/lexical-core/tests/internal-transformer-fallbacks.test.ts`

## Prior art

_not recorded_
