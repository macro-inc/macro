---
pr: 1532
title: "fix(notifications): draw the filter menu with the shared menu pieces"
date: 2026-12-14
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListDropdowns.tsx"
  - "apps/web/src/components/view-shell/index.ts"
  - "apps/web/src/features/agents-view/components/ConversationListControls.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-filter-drawer.tsx"
  - "apps/web/src/features/notifications-inbox/components/inbox-filter-menu.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/notifications-inbox.ts"
  - "docs/agent-guide/notifications.md"
  - "postmortems/2026/2026-12-14-pr1532-draw-the-filter-menu-with-the-shared-menu-pieces.md"
severity: user-facing
source: written
---

# fix(notifications): draw the filter menu with the shared menu pieces

[#1532](https://github.com/macro-inc/macro-internal/pull/1532).

## Symptom

The Notifications filter menu drew two lines between its sections, its Select
all and None controls looked like stray menu rows, and its Reset filters footer
had no padding and did not match the Clear filters footer of other filter menus.

## Root cause

`Dropdown.Content` draws a divider between its direct children
(`divide-y`). `inbox-filter-menu.tsx` added `Dropdown.Separator`s with their
own `border-t`, so each separator added a second line, and its reset row was a
bare `Dropdown.Item` outside any `Dropdown.Group`, so it lost the group's
padding. The menu was hand-built instead of reusing `ListFilterDropdown`'s
footer.

## Fix

Each section is a `Dropdown.Group` and the separators are gone. Select all and
None are the shared ghost `Button`. Kobalte menus swallow Tab, so the menu
takes Tab in the capture phase and cycles focus between its rows and the two
buttons; it opens on the first row. The footer is `ListFilterClearItem`, extracted from
`ListFilterDropdown` and shared with the agents filter menu. The touch sheet
uses the shared Clear all label.

## How it was found

User report.

## Prevention

No test added: no test covers the menu's layout. With `ListFilterClearItem`
shared, the filter menus have one copy of the footer, so it cannot drift.

## Prior art

[#13812](https://github.com/macro-inc/macro/pull/13812): a hand-built Drive
filter menu was replaced with the app's shared filter menu pieces.
[#6500](https://github.com/macro-inc/macro/pull/6500): new filter menus reuse
the existing filter menu interiors.
Pattern: hand-built filter menus drift from the shared ones; reuse the shared
pieces.
