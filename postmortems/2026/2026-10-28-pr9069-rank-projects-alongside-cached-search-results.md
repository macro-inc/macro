---
pr: 9069
title: "fix(mentions): rank projects alongside cached search results"
date: 2026-10-28
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/browser-test/mention-ranking.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/mention-ranking.html"
  - "apps/web/src/features/channel/Input/browser-test/mention-ranking.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEntityMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEntityMention.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mention-ranking.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mention-ranking.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.ts"
  - "docs/agent-guide/media/mentions/project-ranking-desktop.png"
  - "docs/agent-guide/media/mentions/project-ranking-phone.png"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(mentions): rank projects alongside cached search results

[#9069](https://github.com/macro-inc/macro/pull/9069), merged 2026-10-28.

## Symptom

Matching project results appeared behind cached documents and tasks in the mention menu even when the project name was a closer match.

## Root cause

The menu appended project results after cached document results before choosing preview rows.

## Fix

Combine the loaded entity sources before ranking with `MENTION_RANKING_CONFIG` in `mention-ranking.ts`. Share the ranking with desktop and phone menus while keeping People pinning.

## How it was found

_not recorded_

## Prevention

Add `mention-ranking.test.ts` and extend `useEntityMention.test.ts`. `mention-ranking.browser.e2e.ts` checks desktop and phone ordering and project chip insertion.

## Prior art

None found.
