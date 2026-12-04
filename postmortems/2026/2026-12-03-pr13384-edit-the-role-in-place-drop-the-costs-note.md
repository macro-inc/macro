---
pr: 13384
title: "fix(teammate-sidebar): edit the role in place, drop the Costs note"
date: 2026-12-03
area: "teammate-sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts"
  - "apps/web/src/features/teammate-sidebar/components/teammate-identity.tsx"
  - "apps/web/src/features/teammate-sidebar/views/panes/costs-pane.tsx"
  - "apps/web/src/lib/i18n/locales/en/teammate-sidebar.ts"
severity: user-facing
source: backfilled
---

# fix(teammate-sidebar): edit the role in place, drop the Costs note

[#13384](https://github.com/macro-inc/macro/pull/13384), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Feedback on the teammate side panel:
- Clicking the teammate's role opened a taller, padded box, which moved the text.
- The empty-role placeholder was long.
- The Costs pane showed the line "Actual AI model usage at API prices.", which isn't needed.

## Fix

- The role field is now a bare one-line `textarea`, set exactly like the line it replaces: same font size, line height, horizontal padding and centring.
  - It sits in the same place and grows only when the role wraps.
  - A soft hover background shows it is being edited.
- The placeholder is "Add role".
- The Costs note is removed.
- Browser tests check that opening the field leaves the line's position below the name and its height unchanged, on desktop and phone, and that an empty role shows "Add role".

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts`

## Prior art

_not recorded_
