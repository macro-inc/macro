---
pr: 13345
title: "fix(soup): let Enter on a button beside the list press it"
date: 2026-12-03
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts"
  - "apps/web/src/components/list/browser-test/list-enter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/member-access/soup-list-keys.tsx"
  - "apps/web/src/features/crm/components/crm-create-menu.tsx"
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/features/crm/components/pipeline-sidebar.tsx"
  - "apps/web/src/features/crm/components/record-visibility-filter.tsx"
  - "apps/web/src/features/crm/crm-merge.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(soup): let Enter on a button beside the list press it

[#13345](https://github.com/macro-inc/macro/pull/13345), merged 2026-12-03.

## Symptom

Pressing Enter on a focused Filter, Sort, or selection-toolbar button beside a Soup list could open the highlighted row.

## Root cause

The split-wide capture handler yielded only to reminder buttons or controls with an explicit Enter marker.

## Fix

Soup uses the shared list interaction rule so native controls outside the row container receive Enter. The list still handles Enter on ordinary in-row controls such as selection checkboxes.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts` covers focused controls beside the list.

## Prior art

- [#13305](https://github.com/macro-inc/macro/pull/13305): handled the same key routing in Customers with per-control markers.
