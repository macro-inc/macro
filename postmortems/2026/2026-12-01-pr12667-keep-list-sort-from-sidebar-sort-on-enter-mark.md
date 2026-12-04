---
pr: 12667
title: "fix(crm): keep list sort from sidebar, sort on Enter, mark sorted column"
date: 2026-12-01
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/primitives/apply-view.test.ts"
  - "apps/web/src/features/crm/primitives/apply-view.ts"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/list-sort-header.test.tsx"
  - "apps/web/src/features/crm/views/list-sort-header.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): keep list sort from sidebar, sort on Enter, mark sorted column

[#12667](https://github.com/macro-inc/macro/pull/12667), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Three problems with the Companies and People sorts added in #12535:

- Picking **Companies** or **People** in the Customers sidebar, even the list already open, put a name sort back to Last interaction (Last contacted) and overwrote the stored sort.
- **Enter** on a focused column header opened the list's focused row instead of sorting. **Space** worked.
- Both sortable headers showed a down arrow whatever the sort, told apart only by a shade of grey, so you couldn't see which column the list was sorted by.

## Fix

- **Sidebar.** The sidebar builds a view config without a sort and applies it, and applying a view resets a missing sort to Last interaction. `createApplyCrmView` now takes `{ keepSort: true }`, which leaves the current sort and its direction alone. The sidebar passes it for Companies, People and lists, which share one sort. A saved or default view still applies its own sort, or Last interaction when it names none.
- **Enter.** The Soup view's Enter hotkey runs at the document, during capture, before the button sees the key. It already skips buttons marked `data-owns-enter`, so the header button now carries that attribute. Enter then activates the button natively and sorts like Space or a click. After a mouse click the header hands focus back to the list (`host.focus()`, as Search's "more chats" button does), so a later Enter still opens the highlighted row. A header reached by keyboard keeps focus.
- **Arrow.** Only the sorted column shows its arrow (down for the sort's own order, up once reversed). The other sortable header shows a muted arrow on hover or keyboard focus. That arrow keeps its space, so the label does not move.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/primitives/apply-view.test.ts`
- `apps/web/src/features/crm/views/crm-workspace.test.tsx`
- `apps/web/src/features/crm/views/list-sort-header.test.tsx`

## Prior art

_not recorded_
