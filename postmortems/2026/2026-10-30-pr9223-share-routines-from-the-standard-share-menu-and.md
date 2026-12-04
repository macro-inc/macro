---
pr: 9223
title: "fix(routines): share routines from the standard Share menu and by mention"
date: 2026-10-30
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/routines/core/template.test.ts"
  - "apps/web/src/features/routines/core/template.ts"
  - "apps/web/src/features/routines/queries/routines.ts"
  - "apps/web/src/features/routines/queries/templates.ts"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/features/routines/routine-mentions.ts"
  - "apps/web/src/features/routines/routine-template.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "apps/web/src/features/routines/views/share-template-dialog.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.test.tsx"
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenuController.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/entityUtils.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mention-ranking.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mentionHandlers.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/mentionsUtils.ts"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareDialogFrame.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(routines): share routines from the standard Share menu and by mention

[#9223](https://github.com/macro-inc/macro/pull/9223), merged 2026-10-30.

## Symptom

Sharing a routine required filling a separate template dialog, and its owner could not share it through a channel mention.

## Root cause

Routine sharing exposed template construction directly and omitted routine items from the mention picker.

## Fix

Use the standard Share menu and publish the routine template from its references and defaults through `templateShareBody`. Allow the owner to select a routine in a channel composer and share the template through the mention flow.

## How it was found

_not recorded_

## Prevention

Update template, routine detail, forwarding and mention coverage in `template.test.ts`, `routine-detail.test.tsx`, `ForwardToChannel.test.tsx` and `MentionsMenu.test.tsx`.

## Prior art

- [#9141](https://github.com/macro-inc/macro/pull/9141): Earlier feature gate for routine template sharing.
