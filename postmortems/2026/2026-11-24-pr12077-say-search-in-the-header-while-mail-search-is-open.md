---
pr: 12077
title: "fix(email): say Search in the header while mail search is open"
date: 2026-11-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): say Search in the header while mail search is open

[#12077](https://github.com/macro-inc/macro/pull/12077), merged 2026-11-24.

## Symptom

Opening the empty Mail search field could leave the header labeled with the previously selected view.

## Root cause

The email view derived `shownTab` from the underlying tab until a search had words.

## Fix

`email-view-context.tsx` uses the Search label while the field is open or holds text, except when a scoped query with words supplies a view name. Closing search restores the tab label.

## How it was found

_not recorded_

## Prevention

`email-search-navigation.test.tsx` and `email-view-context.test.tsx` cover the active header and selection state.

## Prior art

- [#11998](https://github.com/macro-inc/macro/pull/11998): Hid Inbox tabs during scoped search.
- [#12040](https://github.com/macro-inc/macro/pull/12040): Hid Inbox tabs as soon as search opened.
