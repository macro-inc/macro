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
source: backfilled
---

# fix(bots): simplify setup and collapse advanced options

[#8391](https://github.com/macro-inc/macro/pull/8391), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Bot setup mixes the basic token-and-SDK workflow with agent and ownership options, making it unclear what a bot is or how to use one.

## Fix

- Explain that a bot is an account a program uses to read and send channel messages: create it, add it to channels, and use its token with the Macro SDK.
- Keep Profile and Channels visible and put Agent and Ownership under a collapsed **Advanced** section. Existing bots also keep their Agent control under Advanced.
- Label team sharing **Mentionable**, explain teammate @mentions and team ownership, and describe Agent as **Show in model selector**.
- Label the generated credential **Bot token** and update the web guide and Bots walkthrough.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
