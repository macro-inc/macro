---
pr: 11046
title: "fix(mentions): rank matching names before recent people"
date: 2026-11-17
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/browser-test/mention-ranking.tsx"
  - "apps/web/src/features/channel/Input/browser-test/people-ranking.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mention-ranking.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(mentions): rank matching names before recent people

[#11046](https://github.com/macro-inc/macro/pull/11046), merged 2026-11-17.

## Symptom

A recent scattered-letter match could appear before a literal person match in scoped mentions and then be pinned on mobile.

## Root cause

Scoped people gave the matches equivalent relevance before recency and mobile pinning.

## Fix

`useUsersMention.ts` uses shared name tiers for scoped people, and `mention-ranking.ts` marks person items for that ranking in mixed results. Recency breaks ties within the relevance tiers.

## How it was found

_not recorded_

## Prevention

`useUsersMention.test.ts` and `features/channel/Input/browser-test/people-ranking.browser.e2e.ts` cover ordering and selection.

## Prior art

None found.
