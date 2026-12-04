---
pr: 12116
title: "fix(email): remember settled Mail searches without breaking leaving Mail"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.test.tsx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/recent-searches.test.ts"
  - "apps/web/src/features/email-view/search/recent-searches.ts"
  - "apps/web/src/features/email-view/views/mobile/email-search.test.tsx"
  - "apps/web/src/features/email-view/views/mobile/email-search.tsx"
  - "apps/web/tests/email-e2e/list-search.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): remember settled Mail searches without breaking leaving Mail

[#12116](https://github.com/macro-inc/macro/pull/12116), merged 2026-11-25.

## Symptom

Leaving Mail could change the URL without opening the next view. Pressing Back while the search field had focus could also crash the app.

## Root cause

Search blur during `ListHeader` teardown synchronously read the Mail data source and could dispose a Solid owner twice.

## Fix

Restore settled search history behavior. In `create-email-search-suggestions.ts`, skip blur work for a field that was not focused and defer result checks and saving to a microtask after teardown.

## How it was found

Email browser failures reproduced navigation commit errors. A separate Back regression failed on main with the field focused.

## Prevention

`create-email-search-suggestions` unit tests cover focus and deferred reads, and `list-search.spec.ts` covers Back with the field focused.

## Prior art

- [#12080](https://github.com/macro-inc/macro/pull/12080): It introduced settled search history and the synchronous teardown read.
- [#12112](https://github.com/macro-inc/macro/pull/12112): It reverted the earlier change after navigation broke.
- [#12105](https://github.com/macro-inc/macro/pull/12105): It fixed a similar teardown problem in search field registration.
