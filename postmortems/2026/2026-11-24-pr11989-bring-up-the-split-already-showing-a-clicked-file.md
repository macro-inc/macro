---
pr: 11989
title: "fix(crm): bring up the split already showing a clicked file"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/route-views.tsx"
severity: user-facing
source: enriched
---

# fix(crm): bring up the split already showing a clicked file

[#11989](https://github.com/macro-inc/macro/pull/11989), merged 2026-11-24.

## Symptom

Clicking a CRM record file could leave Customers active even when the file was already open in another split.

## Root cause

`openItem` navigated while the destination split was already active. Its no-op activation let the focus tracker give activation back to the clicked pane.

## Fix

`route-adapter.ts` activates Customers before routing, so the destination activation is the final one. `createCrmRoute` receives the pane's activation and entry-state functions together.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/route-adapter.test.tsx` adds split activation coverage.

## Prior art

- [#9114](https://github.com/macro-inc/macro/pull/9114): Established activate-before-replace behavior in the shared split opener.
