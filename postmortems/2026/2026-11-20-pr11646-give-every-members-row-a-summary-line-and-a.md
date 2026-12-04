---
pr: 11646
title: "fix(settings): give every Members row a summary line and a \u22ef"
date: 2026-11-20
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/TeamMembers.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/fixture.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/features/settings/components/team-agent-row.tsx"
  - "apps/web/src/features/settings/components/team-member-row.tsx"
  - "apps/web/src/features/settings/components/team-seat-plan-select.test.tsx"
  - "apps/web/src/features/settings/components/team-seat-plan-select.tsx"
  - "apps/web/src/features/settings/views/mobile/team-member-menu.tsx"
  - "apps/web/src/features/settings/views/shared/team-member-menu.ts"
  - "apps/web/src/features/settings/views/team-member-menu.tsx"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/i18n/locales/en/team-members.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/settings.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: backfilled
---

# fix(settings): give every Members row a summary line and a ⋯

[#11646](https://github.com/macro-inc/macro/pull/11646), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

On phones, Settings › Team › Members squeezed every row's plan, role, CRM and remove controls in beside the name. Owner and admin names were cut to a few characters, and member rows wrapped their controls onto a second line, so they were twice as tall. The controls themselves were mixed: a menu in some rows, plain text in others, and a greyed-out trash icon on the owner's row. Desktop showed the same crowded cluster on every row.

## Fix

Every row (owner, admin, member and agent) now has one shape at every width, laid out like a Settings › Machines row:

- **The row:** the picture, name and email, then one muted summary line: role · plan. When they apply, the line adds **Pro at renewal** (a Max seat moving down) or **No CRM access**. An agent's summary line is its status.
- **The ⋯:** it holds everything the viewer can change, in this order: **Plan**, **Role**, **CRM access**, **Remove from team**. Agents get **Change voice** and **Remove agent**. Like Machines (`ComputerActionsMenu`), it's a `Dropdown` on desktop and a `MobileDrawer` sheet on touch. The switch lives in `TeamMembers.tsx`, which is added to the device-composition rule's entries.
- **Choosing:** picking a plan or role makes the change and closes the menu. CRM access toggles in place. Remove opens the existing confirmation. **Keep Max** sits under Plan for a Max seat that's scheduled to drop.
- **Locked settings:** a setting the viewer can't change stays in its place, disabled, with the reason written under it. Examples: the owner's role, removing the owner or yourself, and CRM access for owners and admins.
- **Who sees the ⋯:** only owners and admins. Other members see the summary lines and no ⋯.
- **Narrow rows:** on rows under 480px, names and emails wrap instead of truncating, as Machines' names do. A long address breaks before its `@`. Desktop truncates as before.

## How it was found

_not recorded_

## Prevention

The team-agents browser suite runs at 1440, and at 390, 360, 320 and 820px with touch. It covers:

- one row shape for owners, admins and members;
- names in full;
- the ⋯ ending the row as a 44px touch target;
- each ⋯ item for member, owner, admin-viewer and agent rows, including choosing a role and a plan;
- CRM access toggling in place, plus a failed save and its retry;
- the Remove confirmation and its Cancel;
- Keep Max;
- the ⋯ being absent for members.

## Prior art

_not recorded_
