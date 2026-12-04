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
source: backfilled
---

# fix(mentions): separate CRM records from people

[#9390](https://github.com/macro-inc/macro/pull/9390), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

CRM contact records appeared alongside Macro users in People, obscuring the distinction between mentioning a person and linking a CRM record.

## Fix

- Group contacts and companies under **Contacts & Companies**, leaving People for Macro users and groups.
- Preserve contact links when a contact shares an email with a Macro user, and keep user-only and company-only pickers restricted.
- Page company and contact results together and expose View all whenever another page is available.
- Keep the mobile list and Macro-user pinning, with browser coverage for contact insertion and pagination.

Desktop and phone captures use synthetic data:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/crm-mentions.browser.e2e.ts`
- `apps/web/src/features/channel/Input/browser-test/mention-ranking.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/people-mentions.test.ts`

## Prior art

_not recorded_
