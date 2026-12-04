---
pr: 9650
title: "fix(databases): paint grid rows opaque over the row lines"
date: 2026-11-05
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/editor.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/editor.tsx"
  - "apps/web/src/features/database/components/database-table.tsx"
severity: user-facing
source: enriched
---

# fix(databases): paint grid rows opaque over the row lines

[#9650](https://github.com/macro-inc/macro/pull/9650), merged 2026-11-05.

## Symptom

Opening a wrapping CRM pipeline cell let horizontal grid lines cut through that row and the rows below.

## Root cause

`DatabaseTable` drew repeated row lines at the estimated height beneath transparent virtual rows. A taller row exposed lines at the old spacing.

## Fix

`database-table.tsx` paints an opaque surface on each row and layers the hover and highlight colors over it. The background lines cannot show through expanded rows.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/browser-test/editor.browser.e2e.ts` checks that a wrapping cell opens over opaque rows and closes in place.

## Prior art

None found.
