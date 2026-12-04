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
source: backfilled
---

# fix(routines): share routines from the standard Share menu and by mention

[#9223](https://github.com/macro-inc/macro/pull/9223), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Sharing a routine opened its own dialog that looked nothing like the app's
other Share menus. Before anything could be sent, it made the owner
configure a template: a "People get a template, not your routine" notice, a
description, and a per-reference "What changes for each person" form. Owners
also couldn't share a routine the way they share anything else, by
mentioning it in a channel.

## Fix

A routine still runs as its owner, so what people receive is a template
(the existing backend snapshot). Publishing it is now implicit and uses
defaults:

```
Share dialog: Share / Copy Link ─┐
                                 ├─> publishRoutineTemplate(id)
Channel a teammate: pick own routine ─┘     fetch routine + current template
                                       PUT template (owner's mention + time zone
                                       fill in as the activator; others shared;
                                       fills an earlier template chose are kept)
                                    └─> send mention / copy link / insert chip
```

The message renders the existing template card, so channel members can
**Activate for me**.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/core/template.test.ts`
- `apps/web/src/features/routines/routine-detail.test.tsx`
- `apps/web/src/lib/core/component/ForwardToChannel.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`

## Prior art

_not recorded_
