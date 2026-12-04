---
pr: 8718
title: "fix(notifications): keep the phone prompt off email threads and search"
date: 2026-10-24
area: "notifications"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/email-thread/views/email-thread.tsx"
  - "apps/web/src/lib/core/component/Toast/ToastRegion.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep the phone prompt off email threads and search

[#8718](https://github.com/macro-inc/macro/pull/8718), merged 2026-10-24.

## Symptom

On phones, the browser notification prompt could cover the last email attachment or the bottom search results.

## Root cause

The full-frame email thread and mobile search roots did not expose the hold marker used by prompt regions.

## Fix

Add `data-holds-prompts` to the touch email thread and mobile search results, and use it in the toast region so prompts wait while those panes are active.

## How it was found

A 390 px viewport check showed the prompt intercepting taps on an attachment and covering search rows.

## Prevention

Document when to mark full-frame touch views in `.agents/rules/web/mobile.md`.

## Prior art

- [#8707](https://github.com/macro-inc/macro/pull/8707): Introduced prompt holding for the touch email composer and popovers.
- [#8641](https://github.com/macro-inc/macro/pull/8641): Earlier fix for the prompt covering phone drawers.
