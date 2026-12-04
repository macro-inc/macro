---
pr: 11752
title: "fix(shortcuts): move Tab only along the tabs at the top of the pane"
date: 2026-11-23
area: "shortcuts"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/browser-test/view-tabs.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/view-tabs.html"
  - "apps/web/src/components/view-shell/browser-test/view-tabs.tsx"
  - "apps/web/src/components/view-shell/use-view-tab-hotkeys.test.ts"
  - "apps/web/src/components/view-shell/use-view-tab-hotkeys.ts"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/drive-view/views/drive-workspace.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/email-search-focus.test.tsx"
  - "apps/web/src/features/email-view/email-search-focus.ts"
  - "apps/web/src/features/home/components/HomeTabs.tsx"
  - "apps/web/src/features/new-home/components/new-home-tabs.tsx"
  - "apps/web/src/features/new-home/new-home-notifications.tsx"
  - "apps/web/src/features/new-home/new-home-tab-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/search-ask-ai-button.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-tabs.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/notifications-inbox/components/inbox-status-tabs.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-frame.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsSidebar.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsStatusTabs.tsx"
  - "apps/web/src/features/reviews-view/views/ReviewsListHeader.tsx"
  - "apps/web/src/features/settings/Settings.tsx"
  - "apps/web/src/features/settings/Shortcuts.tsx"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.test.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/settings-nav.ts"
  - "apps/web/src/lib/i18n/locales/en/tabs.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/list.ts"
  - "apps/web/tests/email-e2e/ways-list1-tabs.spec.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(shortcuts): move Tab only along the tabs at the top of the pane

[#11752](https://github.com/macro-inc/macro/pull/11752), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Tab meant something different in every view. Mail cycled its header tabs while its number keys picked sidebar folders. Tasks, Drive, Reviews and Calls walked their sidebars, New Home walked two rows of tabs as one list, and the Search page sent the query to Ask AI. Each binding sat on the whole split and fired from any focus that was not a text field, so Tab closed an open email thread, pull request, database or canvas, and left the email composer from its buttons. Mail, Tasks and Reviews registered from their sidebars, so a collapsed sidebar or a window under 720px had no tab keys at all.

## Fix

`useViewTabHotkeys` takes the top-bar `Tabs` element and decides when the key is pressed:

- The keys act only while that element is on screen.
- The key's target must be the page, the split, a hotkey-scope container or a list grid inside the view-shell region that holds the tabs.
- When the split itself has focus, the last element the user pressed or focused decides which pane they are in. A click on plain text in a detail beside the list focuses the split itself.

Every caller registers beside its tabs: Mail's header, Reviews' list header, New Home's tab bar, the standalone inbox's All and Unread, Chat's old rail tabs (sections off), and the soup view's header tabs and collapsed dropdown. The per-view guards this replaces are removed: `switchesEmailTabs`, the Tasks open-item check and the document's Tab override.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/browser-test/view-tabs.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/view-tabs.html`
- `apps/web/src/components/view-shell/browser-test/view-tabs.tsx`
- `apps/web/src/components/view-shell/use-view-tab-hotkeys.test.ts`
- `apps/web/src/features/email-view/email-search-focus.test.tsx`
- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`
- `apps/web/src/features/tasks-view/components/TasksSidebar.test.tsx`
- `apps/web/tests/email-e2e/ledger/manifest/list.ts`
- `apps/web/tests/email-e2e/ways-list1-tabs.spec.ts`

## Prior art

_not recorded_
