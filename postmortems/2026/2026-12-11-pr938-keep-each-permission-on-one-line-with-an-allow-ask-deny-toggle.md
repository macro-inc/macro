---
pr: 938
title: "fix(agent-permissions): keep each permission on one line with an Allow/Ask/Deny toggle"
date: 2026-12-11
area: "agent-permissions"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-permissions/components/permission-select.tsx"
  - "apps/web/src/features/agent-permissions/components/permission-table.tsx"
  - "apps/web/src/features/agent-permissions/components/permission-toggle.tsx"
  - "apps/web/src/features/agent-permissions/components/settings-wording.ts"
  - "apps/web/src/features/agent-permissions/core/policy-table.test.ts"
  - "apps/web/src/features/agent-permissions/core/policy-table.ts"
  - "apps/web/src/lib/i18n/locales/en/agent-permissions.ts"
  - "postmortems/2026/2026-12-11-pr938-keep-each-permission-on-one-line-with-an-allow-ask-deny-toggle.md"
severity: user-facing
source: written
---

# fix(agent-permissions): keep each permission on one line with an Allow/Ask/Deny toggle

[#938](https://github.com/macro-inc/macro-internal/pull/938).

## Symptom

In Settings → Agents, an agent's permissions in a narrow split showed each
action's name on one line and a full-width Allow/Ask/Deny dropdown on the
next, instead of the designed segmented toggle beside the action.

## Root cause

`PermissionTable` rows used `flex-wrap` and `PermissionSelect` switched to
`w-full` under 480px of its container, so in a narrow pane every menu wrapped
onto its own line. The dropdown also departed from the design, which shows a
three-way segmented toggle.

## Fix

Replaced `PermissionSelect` with `PermissionToggle`, a fixed-width shared
`Tabs` segmented control, and dropped the wrapping so the name truncates
before the toggle moves. Picking the default state on an exception now drops
the exception, replacing the "Use default" menu item.

## How it was found

Internal report with screenshots comparing the design and the dev build.

## Prevention

None added: the layout is visual; the exception mapping has a unit test in
`core/policy-table.test.ts`.

## Prior art

None found.
