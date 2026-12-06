---
pr: 12118
title: "fix(crm): tidy email blacklist rows and the sharing dialog's spacing"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/privacy/selective.browser.e2e.ts"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): tidy email blacklist rows and the sharing dialog's spacing

[#12118](https://github.com/macro-inc/macro/pull/12118), merged 2026-11-25.

## Symptom

CRM email settings showed unusable Remove buttons in team blacklist rows. Long domains also displaced buttons on phones, and sharing dialog sections ran together.

## Root cause

Team blacklist rows always rendered the action, the narrow row allowed controls to wrap, and the dialog sections lacked spacing.

## Fix

The team blacklist renders Remove only when permitted. Blacklist rows wrap the domain within its label area, and the sharing dialog spaces its sections.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts` and `selective.browser.e2e.ts` cover row actions and the dialog layout.

## Prior art

None found.
