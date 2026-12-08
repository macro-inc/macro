---
pr: 13278
title: "fix(crm): merge review keyboard, focus, and restoring archived people"
date: 2026-12-03
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/components/ui/components/RadioGroup.test.tsx"
  - "apps/web/src/components/ui/components/RadioGroup.tsx"
  - "apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-review.tsx"
  - "apps/web/src/features/crm/crm-merge.test.ts"
  - "apps/web/src/features/crm/crm-merge.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): merge review keyboard, focus, and restoring archived people

[#13278](https://github.com/macro-inc/macro/pull/13278), merged 2026-12-03.

## Symptom

CRM merge review could add extra radio tab stops, restore focus to the split rather than the opener, or tell a user to restore an archived contact without offering the action.

## Root cause

The radio group left a fallback item in the tab sequence, and merge dismissal used list focus without capturing its opener. Archived-contact review rows lacked restore wiring.

## Fix

`RadioGroup.tsx` tracks a single tab stop. `crm-merge.tsx` restores the original control when possible, and `merge-dialog.tsx` can restore an archived contact and refresh the pending review.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/ui/components/RadioGroup.test.tsx` and `apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts` cover keyboard and review behavior.

## Prior art

None found.
