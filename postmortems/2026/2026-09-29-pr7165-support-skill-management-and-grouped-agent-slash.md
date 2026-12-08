---
pr: 7165
title: "fix(ai): support skill management and grouped agent slash menus"
date: 2026-09-29
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownConfigBuilder.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/buildHandleFromConfig.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/AgentCommandsMenu/AgentCommandRow.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/AgentCommandsMenu/AgentCommandsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/AgentCommandsMenu/filterCommands.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/AgentCommandsMenu/index.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SkillsMenu/PullRequestRow.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SkillsMenu/SkillActions.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SkillsMenu/SkillsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/SkillsMenu/SkillsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/agent-commands/agentCommandsPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/agent-commands/agentCommandsPlugin.ts"
  - "apps/web/src/lib/queries/soup/slash-menu-pull-requests.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(ai): support skill management and grouped agent slash menus

[#7165](https://github.com/macro-inc/macro/pull/7165), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

`MarkdownShell` used a dedicated `AgentCommandsMenu` whose input was limited to advertised commands.

## Fix

`MarkdownShell.tsx` switches agent slash entry to `SkillsMenu`. The builder and composer pass through skills, pull requests, and advertised commands, and the menu supports skill actions.

## How it was found

_not recorded_

## Prevention

`SkillsMenu.test.tsx` and `agentCommandsPlugin.test.ts` add coverage for the updated menu and trigger behavior.

## Prior art

None found.
