---
pr: 13305
title: "fix(crm): let Enter press focused Customers controls, not open the row"
date: 2026-12-03
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/member-access/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/member-access/soup-list-keys.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx"
  - "apps/web/src/features/crm/components/crm-create-menu.tsx"
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/features/crm/components/pipeline-sidebar.tsx"
  - "apps/web/src/features/crm/components/record-visibility-filter.tsx"
  - "apps/web/src/features/crm/crm-merge.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): let Enter press focused Customers controls, not open the row

[#13305](https://github.com/macro-inc/macro/pull/13305), merged 2026-12-03.

## Symptom

Pressing Enter on a focused Customers action could open the highlighted record instead of activating the control.

## Root cause

Soup registers Enter for the whole split and yields only to a control marked `data-owns-enter`. Customers actions lacked the marker.

## Fix

Mark Customers controls that own Enter. After mouse selection of a sidebar view, focus the list so its Enter shortcut still works there.

## How it was found

_not recorded_

## Prevention

Cover focused controls and the mouse path in `apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts`.

## Prior art

None found.
