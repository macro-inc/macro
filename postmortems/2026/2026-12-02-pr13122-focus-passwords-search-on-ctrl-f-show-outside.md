---
pr: 13122
title: "fix(search): focus Passwords search on Ctrl+F, show outside queries"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/features/passwords/views/vault-search.test.tsx"
  - "apps/web/src/features/passwords/views/vault-search.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
severity: user-facing
source: backfilled
---

# fix(search): focus Passwords search on Ctrl+F, show outside queries

[#13122](https://github.com/macro-inc/macro/pull/13122), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

- **Passwords:** Ctrl/Cmd+F did nothing. The vault's header search registered no focus (`registerFocus={() => {}}`) and no shortcut, so only the pointer could reach the field. The other list views focus their header field on that key.
- **Every list header:** the shared `ListHeaderSearch` opens only for a query it has when it mounts. A query the view sets later from outside the field left it collapsed to its icon while the search was on, with the query out of sight.

## Fix

- `VaultSearch` (`features/passwords/views/vault-search.tsx`) holds the vault's header search. As `TasksHeader` and Reviews do, it registers `useViewControlHotkeys` on the split's hotkey scope (desktop, active pane), with `search.run` calling the field's registered focus. Like Reviews, which gates the shortcut on its list being visible, it stays off while a narrow pane draws the open item over the list (`detail.placement() === 'replace'`), where the header stays mounted out of sight. `VaultView` renders it in place of the inline field.
- `ListHeaderSearch` opens when the view sets a non-empty query from outside. This extends the existing rule that a view restored with a search starts with its field open. A view that keeps the open state itself (Email) is asked through `onOpenChange`.
- Tests:
  - `vault-search.test.tsx` presses the platform's Ctrl/Cmd+F through the real hotkey engine. It checks that the field takes focus, and that nothing opens while the item covers the list. Each case fails without its part of the change.
  - Two `ListHeader` tests cover an outside query opening the field and the controlled case. They fail on main.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ListHeader.test.tsx`
- `apps/web/src/features/passwords/views/vault-search.test.tsx`

## Prior art

_not recorded_
