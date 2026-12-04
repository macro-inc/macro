---
pr: 4205
title: "fix(crm): wipe cached company emails on hide/email-sync toggle"
date: 2026-06-18
area: "crm"
crates: []
paths:
  - "js/app/packages/queries/crm/companies.ts"
severity: user-facing
source: backfilled
---

# fix(crm): wipe cached company emails on hide/email-sync toggle

[#4205](https://github.com/macro-inc/macro/pull/4205), merged 2026-06-18.

## Symptom

In the company (CRM) block, hiding/unhiding a company or enabling/disabling email sync left stale email threads on screen until a full page refresh. The two mutations (`useSetCompanyHiddenMutation`, `useSetEmailSyncMutation`) only **invalidated** the soup queries.

`invalidateQueries` marks queries stale but keeps the cached rows and serves them stale-while-revalidate. On hide, the panel also navigates away to the companies list, so the now-inactive email query never refetched — the old emails just sat in the cache. Only a hard refresh (which clears the entire in-memory query cache) made them disappear.

## Root cause

_not recorded_

## Fix

Both mutations now **remove** (wipe) the company's cached email soup queries in addition to the existing invalidations, so the data is physically gone and reloads cold — the same effect the refresh had.

The email threads come from `useCompanyEmailsQuery` (`soup/ast` `astItems` queries): the Team view's `ecd` domain widener and the Me view's `ef` filter tree. A predicate matches those queries by the company's email domains (read from the cached company detail response) and `removeQueries` clears them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
