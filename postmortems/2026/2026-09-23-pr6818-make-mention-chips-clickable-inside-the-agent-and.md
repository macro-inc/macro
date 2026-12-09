---
pr: 6818
title: "fix(web): make mention chips clickable inside the agent and chat composers"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "apps/web/src/lib/core/util/useSplitNavigationHandler.test.tsx"
  - "apps/web/src/lib/core/util/useSplitNavigationHandler.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(web): make mention chips clickable inside the agent and chat composers

[#6818](https://github.com/macro-inc/macro/pull/6818), merged 2026-09-23.

## Symptom

Clicking a mention chip inside the agent composer on Home or Agents did nothing.

## Root cause

`MarkdownShell` stopped click and mouse-down propagation before the delegated handlers from `useSplitNavigationHandler` reached the document.

## Fix

`useSplitNavigationHandler.ts` adds a native-event version for editor decorators. Mention chips listen directly on their own elements and open before the shell stops propagation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/useSplitNavigationHandler.test.tsx` covers delegated and native listeners inside a propagation-stopping shell. `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMention.test.tsx` tests the chip with the real handler.

## Prior art

None found.
