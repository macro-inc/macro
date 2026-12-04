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
source: backfilled
---

# fix(email): search all mail from every view, with in:<view> to narrow

[#11940](https://github.com/macro-inc/macro/pull/11940), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Email search ran inside the open view. A search from Inbox > Signal asked the search service for Signal mail only, so it skipped Noise; Noise skipped Signal; and Focus never asked the server at all: it matched the words against the Focus rows already on the device. People expect a search to cover all their mail, as other mail clients do.

## Fix

- `search/email-search-scope.ts` parses `in:<view>` out of the search text: the last view named wins, an `in:` still being typed is left out of the words, and any other `in:` is searched as a word. The filter lives in the search string, so persistence and recent searches carry it unchanged.
- The data source gets the words and a `searchScope` instead of reading the tab for search. `buildEmailSearchRequest` maps the scope to the filters its list applies, sent to the server before paging: the same fields the tabs already used (`importance`, `done`, `shared`, `view`, `calendar_only`), plus `done: false` for Inbox, Signal and Noise. Focus and Favorites hold the search to their thread ids, as Favorites already did. The Filters menu, the inbox picker, an alias and an open saved view's conditions still apply; only the tab's own slice is dropped. An alias or saved view still checks hits against a list, now the list of the view the search names (All for all mail and Inbox).
- Operator tokens are one generic piece in `components/view-shell/search-operator-text.tsx`, for later operators (from:, has:, dates) to reuse: `splitSearchOperators` marks the tokens a caller recognises, `SearchOperatorText` draws them, and `SearchOperatorOverlay` mirrors an input's text behind the input (which paints its own text transparent and keeps its caret) and follows its horizontal scroll. `SearchBar` and `ListHeaderSearch` take an `operators` prop; a suggestion row can say it `editsQuery`, so picking it keeps the keyboard in the field.
- Search rows now carry `has_received_mail`: `email_db_client::user_history::get_thread_summary_info`, which the search already runs to fill each email hit, also selects `email_threads.has_received_mail`, and the search response and the web search mapper pass it on. A done thread with no received mail (only sent or drafted) is out of the inbox because it was never in it, so it is not labelled Archived, the rule Mark not done already follows. The field defaults to received when absent, so a result from an older server, or a search an agent ran earlier and its session saved, still parses and keeps the label as before.
- The view context exposes `shownTab`, the view a search runs in (`search`, which selects nothing, without an `in:`), which the sidebar, the header's title and tabs, and the phone pills all read, and it routes tab picks during a search through `in:`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/search-operator-text.test.ts`
- `apps/web/src/features/email-view/components/EmailSearchLocation.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/email-view/queries/email-query.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/features/email-view/queries/use-focus-email-source.test.ts`
- `apps/web/src/features/email-view/queries/use-reminder-email-source.test.ts`
- `apps/web/src/features/email-view/queries/use-scheduled-email-source.test.ts`
- `apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts`
- `apps/web/src/features/email-view/search/email-search-scope.test.ts`
- `apps/web/src/features/email-view/views/mobile/email-search.test.tsx`
- `apps/web/src/lib/queries/soup/transform-utils.test.ts`

## Prior art

_not recorded_
