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
source: backfilled
---

# fix(email): switch tabs with Tab while the email list has focus

[#11059](https://github.com/macro-inc/macro/pull/11059), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

In Email, Tab and Shift+Tab switch Focus, Signal and Noise, except while the email list element itself has focus: then the browser's Tab walked the controls inside the rows. Several common paths leave focus on the list: Escape after opening a thread with a click, Escape from the reading pane, and clicking a row action such as the star. After any of them, Tab stopped switching tabs. Tasks, Drive, Home and the Search view switch tabs with Tab while their list has focus.

## Fix

- `switchesEmailTabs` (`email-view/email-search-focus.ts`) now declines Tab only when the event target is inside the list but not the list element itself. The list element switches tabs like the rest of Email.
- A control inside the list (a row's checkbox, sender name, star, archive or Reminders clock, and Load more) keeps Tab's browser meaning, which is what the rule was added for with the Reminders view.
- The search-focus comment and the Email agent guide no longer describe the old rule.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-search-focus.test.tsx`

## Prior art

_not recorded_
