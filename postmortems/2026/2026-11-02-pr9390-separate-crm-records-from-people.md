---
pr: 9390
title: "fix(mentions): separate CRM records from people"
date: 2026-11-02
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-database/core/native-mentions.ts"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/crm-mentions.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/mention-ranking.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/people-mentions.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/people-mentions.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(mentions): separate CRM records from people

[#9390](https://github.com/macro-inc/macro/pull/9390), merged 2026-11-02.

## Symptom

CRM contacts appeared with users in the mention menu's People section.

## Root cause

The menu grouped contact records with people and kept companies as a separate mention source.

## Fix

`MentionsMenu.tsx` and its controller use a CRM source for Contacts & Companies. The menu keeps CRM links distinct from matching user identities and pages contact and company results together.

## How it was found

_not recorded_

## Prevention

`crm-mentions.browser.e2e.ts` covers contact insertion and paging, and the mention menu and controller tests update their source expectations.

## Prior art

None found.
