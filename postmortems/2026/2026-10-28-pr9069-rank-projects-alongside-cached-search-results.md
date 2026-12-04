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
source: backfilled
---

# fix(mentions): rank projects alongside cached search results

[#9069](https://github.com/macro-inc/macro/pull/9069), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Project mentions were appended behind cached document and task results, leaving relevant projects buried even when their names matched the query closely.

## Fix

- Rank loaded mention sources together before selecting preview rows, using a shared FreshSort configuration for name relevance, viewed recency, brevity, and type/name boosts.
- Share the configuration across desktop and phone menus while retaining People pinning, pagination, and broader cache/server matches.
- Cover ranking and project-chip insertion with unit and desktop/phone composer browser regressions, and document where ranking is tuned.

Desktop and phone composer proof uses synthetic search results and the existing static mention renderer:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/mention-ranking.browser.e2e.ts`
- `apps/web/src/features/channel/Input/browser-test/mention-ranking.html`
- `apps/web/src/features/channel/Input/browser-test/mention-ranking.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEntityMention.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mention-ranking.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts`

## Prior art

_not recorded_
