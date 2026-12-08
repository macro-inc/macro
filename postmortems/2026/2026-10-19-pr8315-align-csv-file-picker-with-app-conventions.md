---
pr: 8315
title: "fix(crm): align CSV file picker with app conventions"
date: 2026-10-19
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/import-companies.test.tsx"
  - "apps/web/src/features/crm/views/import-companies.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): align CSV file picker with app conventions

[#8315](https://github.com/macro-inc/macro/pull/8315), merged 2026-10-19.

## Symptom

The company CSV import dialog showed a browser-default file input and inconsistent spacing. A failed read could also prevent choosing the same file again.

## Root cause

The native input was displayed directly and retained its selection state across attempts.

## Fix

Use the shared upload button in `import-companies.tsx` and show the filename with a Change file action. Use standard panel sections, wrap controls on narrow panes and clear the native input for repeated selection.

## How it was found

_not recorded_

## Prevention

Add file retry coverage in `features/crm/views/import-companies.test.tsx`.

## Prior art

None found.
