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
source: enriched
---

# fix(teammate-sidebar): edit the role in place, drop the Costs note

[#13384](https://github.com/macro-inc/macro/pull/13384), merged 2026-12-03.

## Symptom

Editing a teammate's role moved the text into a taller field. The empty role placeholder was long, and the Costs pane showed redundant copy.

## Root cause

The edit state used a padded text field with different geometry from the read-only role line.

## Fix

Use a one-line textarea with matching typography and positioning in `teammate-identity.tsx`, growing it only when text wraps. Shorten the placeholder to “Add role” and remove the Costs note.

## How it was found

Feedback on the teammate side panel identified the editing shift and copy.

## Prevention

Cover layout and the empty placeholder at desktop and phone widths in `apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts`.

## Prior art

None found.
