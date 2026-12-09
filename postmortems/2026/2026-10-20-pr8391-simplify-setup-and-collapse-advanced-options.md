---
pr: 8391
title: "fix(bots): simplify setup and collapse advanced options"
date: 2026-10-20
area: "bots"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Bots/BotAdvancedSection.tsx"
  - "apps/web/src/features/channel/Bots/BotAgentSection.tsx"
  - "apps/web/src/features/channel/Bots/BotCreatePage.tsx"
  - "apps/web/src/features/channel/Bots/BotCreationResult.tsx"
  - "apps/web/src/features/channel/Bots/BotDetailPage.tsx"
  - "apps/web/src/features/settings/BotSettingsList.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(bots): simplify setup and collapse advanced options

[#8391](https://github.com/macro-inc/macro/pull/8391), merged 2026-10-20.

## Symptom

The bot setup UI made it hard to identify the basic token and SDK workflow.

## Root cause

The creation and detail surfaces exposed agent and ownership controls alongside the core setup controls.

## Fix

Keep Profile and Channels visible and move Agent and Ownership into `BotAdvancedSection.tsx`. Clarify the bot token, team sharing, and model selector labels in the bot setup and settings surfaces.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
