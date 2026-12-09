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
source: enriched
---

# fix(ui): show counts inside their buttons instead of on a corner

[#11241](https://github.com/macro-inc/macro/pull/11241), merged 2026-11-20.

## Symptom

The Share button's pending-request count could look like a stray mark or be mistaken for
the number of people with access. Other controls placed their counts inconsistently.

## Root cause

 `ShareTrigger` drew a small count over the icon and above the button edge, and other
count controls implemented their own overlays.

## Fix

`apps/web/src/components/ui/components/Badge.tsx` adds `CountBadge` for inline counts,
hiding zero and capping the display at 99+. Share and other controls place it after the
icon or label, and the share name and tooltip identify pending requests.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/ui/components/Badge.test.tsx` and
`apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx` cover counts and share
labels. `ListDropdowns.test.tsx` and the task header browser suite cover filter count
usage.

## Prior art

- [#7568](https://github.com/macro-inc/macro/pull/7568): Also adds active filter counts to list controls.
