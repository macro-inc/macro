---
pr: 10657
title: "fix(routine-suggestions): size every suggestion card like the dialog's"
date: 2026-11-13
area: "routine-suggestions"
crates:
  - "web"
paths:
  - "apps/web/src/features/routine-suggestions/components/routine-suggestions-card.tsx"
  - "apps/web/src/features/routine-suggestions/components/suggestion-card.tsx"
  - "apps/web/src/features/routine-suggestions/views/suggestion-list-view.test.tsx"
  - "apps/web/src/features/routine-suggestions/views/suggestion-list-view.tsx"
  - "apps/web/src/lib/i18n/locales/en/routine-suggestions.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: enriched
---

# fix(routine-suggestions): size every suggestion card like the dialog's

[#10657](https://github.com/macro-inc/macro/pull/10657), merged 2026-11-13.

## Symptom

Routine suggestion cards in the list and Discover truncated titles, descriptions, and step chains.

## Root cause

Those surfaces used narrower cards than the sidebar dialog and rendered text with truncation.

## Fix

Use one `SuggestionCard` across the dialog and pages, with the dialog's dimensions and wrapped titles and reasons. Standardize the Enabled badge and simplify the sidebar entry border.

## How it was found

_not recorded_

## Prevention

Update `features/routine-suggestions/views/suggestion-list-view.test.tsx`.

## Prior art

None found.
