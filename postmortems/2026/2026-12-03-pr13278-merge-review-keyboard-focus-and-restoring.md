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
source: backfilled
---

# fix(crm): merge review keyboard, focus, and restoring archived people

[#13278](https://github.com/macro-inc/macro/pull/13278), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Four rough edges in the CRM merge dialog and its sharing history:

- In a company merge's review, Tab stopped twice in a group of people: once on the group's first radio, even when that person wasn't the one kept, then on the person kept. Shift+Tab from the person kept landed on that first radio instead of wrapping to the end of the dialog.
- Closing the merge dialog without merging put focus on the list's split, not on the selection toolbar's Merge button that opened it, which was still on screen.
- When a group of people who share an address included an archived person, the review said to restore them but offered only Back and Close. Restoring meant leaving the dialog, finding the person among archived people, and restoring them there.
- Settings → CRM → Sharing history said it lists changes made by you and agents acting for you, but it also lists the changes a merge made.

## Fix

The dialog's focus trap (Kobalte's focus scope) wraps Tab to the first or last element it lists as tabbable, and that list has every radio. A browser gives a radio group one tab stop, on its checked radio. The shared `RadioGroup` now matches that in the DOM: while a group has a checked radio that can take focus, the others get `tabIndex=-1`. Sequential Tab is unchanged, arrows still move the choice, and a group with nothing checked keeps every radio tabbable, as the browser does.

```
before:  … Back → Merge ─wrap─► first radio (unchecked) → checked radio → …
after:   … Back → Merge ─wrap─► checked radio → next group → …
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/ui/components/RadioGroup.test.tsx`
- `apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/merge-review.tsx`
- `apps/web/src/features/crm/crm-merge.test.ts`
- `apps/web/src/features/crm/views/merge-dialog.test.tsx`

## Prior art

_not recorded_
