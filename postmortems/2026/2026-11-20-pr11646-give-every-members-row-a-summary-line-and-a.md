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
source: enriched
---

# fix(settings): give every Members row a summary line and a ⋯

[#11646](https://github.com/macro-inc/macro/pull/11646), merged 2026-11-20.

## Symptom

Team member names were heavily truncated on phones, and row controls took inconsistent amounts of space.

## Root cause

`TeamMembers.tsx` put plan, role, access, and removal controls beside the name and rendered different control shapes for different roles.

## Fix

The settings rows use a common summary and overflow menu. Desktop uses a dropdown, touch uses a drawer, and the menu exposes the permitted member or agent actions.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts` covers the member-row actions and layout.

## Prior art

- [#11578](https://github.com/macro-inc/macro/pull/11578): Added CRM access to the member rows.
