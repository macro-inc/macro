---
pr: 11059
title: "fix(email): switch tabs with Tab while the email list has focus"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/email-search-focus.test.tsx"
  - "apps/web/src/features/email-view/email-search-focus.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): switch tabs with Tab while the email list has focus

[#11059](https://github.com/macro-inc/macro/pull/11059), merged 2026-11-17.

## Symptom

Tab and Shift+Tab stopped switching Email tabs while the list itself had focus.

## Root cause

`switchesEmailTabs` treated the list root the same as its descendant controls and allowed native Tab navigation from both.

## Fix

`email-search-focus.ts` keeps native Tab navigation for controls within the list. The list root now uses the shortcut to switch tabs.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/email-search-focus.test.tsx` covers list focus and descendant controls.

## Prior art

- [#10995](https://github.com/macro-inc/macro/pull/10995): Earlier correction to Tab handling after leaving Email search.
