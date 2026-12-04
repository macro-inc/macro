---
pr: 13639
title: "fix(crm): wrap merged addresses and keep property values in Activity"
date: 2026-12-04
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/activity/components/property-change.tsx"
  - "apps/web/src/features/crm/browser-test/merge-activity.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.tsx"
  - "apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-review.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "docs/agent-guide/activity.md"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-04-pr13639-wrap-merged-addresses-and-keep-property-values-in-activity.md"
severity: user-facing
source: written
---

# fix(crm): wrap merged addresses and keep property values in Activity

[#13639](https://github.com/macro-inc/macro/pull/13639), merged 2026-12-04.

## Symptom

On a phone, the merge review's Different values table cut off the address
that names whose value is dropped, and the table scrolled sideways. In the
desktop Activity side panel, a property change read "changed Story Points to"
with no value.

## Root cause

#13323 put an address label in the dropped value's cell, and the cell could
not break inside a word, so the label overflowed its grid column. In the
Activity row, the property name was fixed width and only the values could
shrink, so a few pixels short of room the new value went to zero width.

## Fix

The values table breaks long words, as its LinkedIn row already did. The
property name truncates first (down to 3ch), by a high shrink weight, and only
then do the values shorten.

## How it was found

The dev check of #13323 on dev, at phone width and in the desktop side panel.

## Prevention

Browser tests at desktop and phone width check that the values table does
not scroll sideways and its owner name stays in its column, and that a
property change's new value keeps its width inside the row while the name
gives way. Both fail on main.

## Prior art

- [#13323](https://github.com/macro-inc/macro/pull/13323) postmortems/2026/2026-12-04-pr13323-tell-same-named-records-apart-in-merge-review-and-activity.md: added the namesake labels and wrapped the Activity merge entry, but not the review's values table.
