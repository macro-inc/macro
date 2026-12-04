---
pr: 11241
title: "fix(ui): show counts inside their buttons instead of on a corner"
date: 2026-11-20
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/HeaderActionButton.tsx"
  - "apps/web/src/components/app/side-panel/SidePanel.test.tsx"
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/components/ui/components/Badge.docs.tsx"
  - "apps/web/src/components/ui/components/Badge.test.tsx"
  - "apps/web/src/components/ui/components/Badge.tsx"
  - "apps/web/src/components/ui/index.ts"
  - "apps/web/src/components/view-shell/ListDropdowns.test.tsx"
  - "apps/web/src/components/view-shell/ListDropdowns.tsx"
  - "apps/web/src/components/view-shell/MobileFilterDrawer.tsx"
  - "apps/web/src/components/view-shell/index.ts"
  - "apps/web/src/features/access-requests/share-request-trigger.tsx"
  - "apps/web/src/features/agents-view/components/ConversationListControls.tsx"
  - "apps/web/src/features/agents-view/components/conversation-filters/conversation-filters.test.tsx"
  - "apps/web/src/features/agents-view/components/conversation-filters/conversation-filters.tsx"
  - "apps/web/src/features/block-email/views/email-thread.test.tsx"
  - "apps/web/src/features/block-fig/components/review-buttons.tsx"
  - "apps/web/src/features/drive-view/filters/use-drive-filters.test.tsx"
  - "apps/web/src/features/drive-view/views/drive-filter-menu.tsx"
  - "apps/web/src/features/drive-view/views/drive-header.tsx"
  - "apps/web/src/features/email-view/components/EmailControls.tsx"
  - "apps/web/src/features/home/components/HomeFilters.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/stubs.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts"
  - "apps/web/src/features/projects/views/mobile/project-detail-header.tsx"
  - "apps/web/src/features/projects/views/projects-collection.test.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/task-list/TaskListControls.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/i18n/locales/en/nav.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(ui): show counts inside their buttons instead of on a corner

[#11241](https://github.com/macro-inc/macro/pull/11241), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The Share button's count of pending permission requests was a 9px digit pinned over the share glyph's corner and past the button's top edge. It read as a stray mark, and people took it for the number of people the item is shared with. Several other icon buttons drew their own corner counts the same way, each with a different size and position.

## Fix

`CountBadge` joins the design system's Badge: an accent pill 16px high with tabular figures, `99+` above 99, and nothing at zero. Its digits take the theme's accent ink (`button-accent-ink`, as checkboxes and accent buttons do), so a light accent gets dark digits. It sits inside its control, after the icon or label, and the control grows to fit it. This is the treatment the shared list filter dropdown already used, so every count now follows that precedent.

- **Share** (every header that uses `ShareTrigger`): the count follows the label. Where narrow headers and phones hide the label, it follows the icon and the button widens instead of staying square. The tooltip and the accessible name say "N pending permission requests".
- **Phone project header:** Share sits in a 40px circular island there. The island now grows from that width, so the icon and the count fit side by side.
- **Moved from corner overlays to the inline count:** the Drive, Projects, Email, Home and Agents list filters (the redesigned Agents sidebar included), the task-list block's filter in documents, the phone filter-drawer trigger and its section headers, the side panel toggle's unseen count, and the Fig comment tool's unread count.
- A count inside a labelled button is hidden by its `aria-label`, so the Fig comment tool names its unread count ("Comment (C), N unread").
- `ShareRequestIcon` and `ListFilterCountBadge` are removed. `HeaderActionButton` takes `count` and `countLabel`, and widens an icon-only size to its labelled size while a count shows.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/side-panel/SidePanel.test.tsx`
- `apps/web/src/components/ui/components/Badge.test.tsx`
- `apps/web/src/components/view-shell/ListDropdowns.test.tsx`
- `apps/web/src/features/agents-view/components/conversation-filters/conversation-filters.test.tsx`
- `apps/web/src/features/block-email/views/email-thread.test.tsx`
- `apps/web/src/features/drive-view/filters/use-drive-filters.test.tsx`
- `apps/web/src/features/projects/browser-test/tasks-header/stubs.tsx`
- `apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts`
- `apps/web/src/features/projects/views/projects-collection.test.tsx`
- `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx`

## Prior art

_not recorded_
