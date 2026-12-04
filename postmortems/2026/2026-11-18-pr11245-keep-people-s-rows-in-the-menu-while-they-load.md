---
pr: 11245
title: "fix(mentions): keep people's rows in the @ menu while they load"
date: 2026-11-18
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionLoadingRows.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionRetryRow.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/user/people-before-agents.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(mentions): keep people's rows in the @ menu while they load

[#11245](https://github.com/macro-inc/macro/pull/11245), merged 2026-11-18.

## Symptom

Discussion mentions could show agents first and replace rows under the cursor when People loaded. A cache timeout could leave People empty until the query changed.

## Root cause

The menu rendered agent results while the directory read was pending and did not repeat a failed read for the same input.

## Fix

Hold People preview rows while the directory first loads. Retry a failed read once and then offer an explicit Retry action, keeping the top assistant row stable.

## How it was found

Development checks timed the loading transitions and reproduced the persistent empty state after a cache timeout.

## Prevention

`MentionsMenu.test.tsx` and `hooks/useUsersMention.test.ts` in the Lexical Markdown mentions menu cover loading and retry behavior.

## Prior art

- [#7198](https://github.com/macro-inc/macro/pull/7198): It addressed movement and reranking of mention rows during data updates.
