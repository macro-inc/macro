---
pr: 549
title: "fix(command): keep category tab shortcuts out of Cmd+K"
date: 2026-12-10
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/features/command/category-hotkeys.ts"
  - "apps/web/src/features/command/state.ts"
  - "apps/web/src/features/command/state.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: written
---

# fix(command): keep category tab shortcuts out of Cmd+K

[#549](https://github.com/macro-inc/macro-internal/pull/549).

## Symptom

Typing "open" in Cmd+K listed "Open Tasks", "Open Agents", "Open category", and the rest of the Cmd+K tab-switching commands at the top of All and Command results, above items whose names start with "Open".

## Root cause

The `o` leader (`COMMAND_MENU_CATEGORY_LEADER_KEY`) was registered in `GlobalHotkeys.tsx` without `hide: true` and with `surfaceNestedCommands: true`, so `useCommandItems` included both the leader and all seven `COMMAND_MENU_CATEGORY_SCOPE` tab-switching commands in Cmd+K results. Opening Cmd+K while `COMMAND_MENU_CATEGORY_SCOPE` was active also captured those commands from the active scope.

## Fix

Extracted `registerCommandMenuCategoryHotkeys` into `apps/web/src/features/command/category-hotkeys.ts` with `hide: true` on the `o` leader and without `surfaceNestedCommands: true`, matching the `g` leader pattern so `getShortcutSheet` (`?`) still lists all `o` then letter bindings while Cmd+K excludes them. Also updated `CommandState`'s `beginOpening()` to exit `COMMAND_MENU_CATEGORY_SCOPE` back to the closest DOM scope before Cmd+K captures commands from any entry point.

## How it was found

User report and local reproduction in Cmd+K.

## Prevention

Added a unit test in `apps/web/src/features/command/state.test.ts` verifying that `registerCommandMenuCategoryHotkeys` keeps `"Open category"` and all seven `"Open …"` commands out of Cmd+K's captured and surfaced command lists, preserves all `o` then letter entries in `getShortcutSheet`, keeps `o` then letter execution working, and exits `COMMAND_MENU_CATEGORY_SCOPE` on `CommandState.toggle()`.

## Prior art

- [#13484](https://github.com/macro-inc/macro/pull/13484): restricted short-query command boosting in `useCommandItems` to word-start matches, which still boosted "Open …" commands for `"open"`.
- [#8230](https://github.com/macro-inc/macro/pull/8230): added `getShortcutSheet` with `includeHidden: true` on leaders and leader-follower expansion so hidden leaders like `g` keep their chord sequences listed under `?`.
