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
source: backfilled
---

# fix(mentions): rank matching names before recent people

[#11046](https://github.com/macro-inc/macro/pull/11046), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Scoped mention lists gave scattered-letter matches the same match score as literal names, allowing recent interactions to put the wrong people first. The phone menu then pinned those results.

## Fix

- Apply the shared exact full-name/first-name, prefix, literal and subsequence tiers to scoped people before recency and phone pinning.
- Preserve exact first-name priority in mixed phone results below the pinned rows.
- Use display names for relevance while retaining email matching, native directory order and existing source scopes.
- Cover stale and missing interaction history, plus desktop keyboard and phone tap selection beside CRM results; document the ordering.

[Desktop screenshot](https://gab-dev.tail90e751.ts.net/mention-name-ranking/desktop.png) · [Phone screenshot](https://gab-dev.tail90e751.ts.net/mention-name-ranking/phone.png) — synthetic composer data.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/mention-ranking.tsx`
- `apps/web/src/features/channel/Input/browser-test/people-ranking.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts`

## Prior art

_not recorded_
