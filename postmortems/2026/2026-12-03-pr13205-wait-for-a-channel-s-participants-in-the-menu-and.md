---
pr: 13205
title: "fix(channels): wait for a channel's participants in the @ menu and say who can be mentioned"
date: 2026-12-03
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/use-channel-participants.ts"
  - "apps/web/src/features/channel/use-message-participants.test.ts"
  - "apps/web/src/features/channel/use-message-participants.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/types.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/messages/configured-message-editor.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/tests/channels-e2e/composer.spec.ts"
  - "apps/web/tests/channels-e2e/harness/api.ts"
  - "apps/web/tests/channels-e2e/harness/composer.ts"
  - "apps/web/tests/channels-e2e/ledger/inventory.tsv"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): wait for a channel's participants in the @ menu and say who can be mentioned

[#13205](https://github.com/macro-inc/macro/pull/13205), merged 2026-12-03.

## Symptom

Typing a channel member's name in the mentions menu could temporarily show no person match or offer their direct-message conversation instead.

## Root cause

The channel composer passed an empty participant list while loading, so `useUsersMention` treated People as a settled closed list. Direct messages appeared under Channels with the other person's name.

## Fix

Pass conversation participant loading, failure, and retry state to the menu. Show a member-specific empty note when the roster has no match and keep the lookup scoped to participants.

## How it was found

_not recorded_

## Prevention

Add hook and menu cases in `useUsersMention.test.ts` and `MentionsMenu.test.tsx`, and channel coverage in `apps/web/tests/channels-e2e/composer.spec.ts`.

## Prior art

- [#11245](https://github.com/macro-inc/macro/pull/11245): Earlier mentions fix that retained people results during loading.
