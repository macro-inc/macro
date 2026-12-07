---
pr: 11940
title: "fix(email): search all mail from every view, with in:<view> to narrow"
date: 2026-11-24
area: "email"
crates:
  - "email_db_client"
  - "models_email"
  - "models_search"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-3663b97b84bf072aaf7d59d5a80d11d7be41bebfba41bed25fb73565737da56e.json"
  - ".sqlx/query-ee347fd5218325f5837fef3721e0ed9a8498db13e2bee2766562d28e23617ff9.json"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/SearchBar.tsx"
  - "apps/web/src/components/view-shell/list-search-keys.ts"
  - "apps/web/src/components/view-shell/search-operator-text.test.ts"
  - "apps/web/src/components/view-shell/search-operator-text.tsx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailEmptyState.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/components/EmailRecentSearches.tsx"
  - "apps/web/src/features/email-view/components/EmailSearchLocation.test.tsx"
  - "apps/web/src/features/email-view/components/EmailSearchLocation.tsx"
  - "apps/web/src/features/email-view/components/EmailSearchSuggestionList.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/constants.ts"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-query.ts"
  - "apps/web/src/features/email-view/queries/email-search.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/email-view/queries/use-focus-email-source.test.ts"
  - "apps/web/src/features/email-view/queries/use-focus-email-source.ts"
  - "apps/web/src/features/email-view/queries/use-reminder-email-source.test.ts"
  - "apps/web/src/features/email-view/queries/use-scheduled-email-source.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/email-search-scope.test.ts"
  - "apps/web/src/features/email-view/search/email-search-scope.ts"
  - "apps/web/src/features/email-view/tab-availability.ts"
  - "apps/web/src/features/email-view/views/mobile/email-search.test.tsx"
  - "apps/web/src/features/email-view/views/mobile/email-search.tsx"
  - "apps/web/src/lib/i18n/locales/en/email-views.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailSearchResponseItemWithMetadataAllOf.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/email_db_client/src/user_history/test.rs"
  - "crates/models_email/src/email/service/message.rs"
  - "crates/models_search/src/email.rs"
  - "crates/models_search/src/email/test.rs"
  - "crates/search_service/src/api/search/email.rs"
  - "crates/search_service/src/api/search/email/test.rs"
  - "crates/search_service/src/api/search/unified/test.rs"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
severity: user-facing
source: enriched
---

# fix(email): search all mail from every view, with in:<view> to narrow

[#11940](https://github.com/macro-inc/macro/pull/11940), merged 2026-11-24.

## Symptom

Searching Mail from Signal or Noise omitted other mail. Focus only searched rows already loaded on the device.

## Root cause

Search inherited the selected view's filters by default, and Focus used local filtering.

## Fix

The Email view searches all indexed mail by default and uses typed `in:` operators for optional view scope. The shared search field renders valid operators as tokens while retaining editable text.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/queries/email-query.test.ts` and `use-email-query.test.ts` cover query scopes, and `apps/web/src/components/view-shell/search-operator-text.test.ts` covers token display.

## Prior art

- [#11050](https://github.com/macro-inc/macro/pull/11050): applied email search filters before pagination, supporting explicit scopes.
