---
pr: 12793
title: "fix(email): read has:attachments, and say search doesn't reach Trash or Spam"
date: 2026-12-01
area: "email"
crates:
  - "docs"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailEmptyState.test.tsx"
  - "apps/web/src/features/email-view/components/EmailEmptyState.tsx"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/email-view/search/email-search-scope.test.ts"
  - "apps/web/src/features/email-view/search/email-search-scope.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/email_operators/test.rs"
  - "crates/search_service/src/api/search/email_operators/typed_operators.json"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "docs/agent-guide/email.md"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(email): read has:attachments, and say search doesn't reach Trash or Spam

[#12793](https://github.com/macro-inc/macro/pull/12793), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

In Mail's search field, two operators people type found nothing:

- `has:attachments` (plural) found nothing while `has:attachment` worked. Both the search service and the field read the plural as two plain words, and the shared fixture marked it as not an operator.
- `in:trash` and `in:spam` showed "No results" under copy saying search covers everything but Spam and Trash. The service read them as labels named "trash" and "spam".

The search index never holds Trash or Spam: the indexer removes mail as it lands there. So `in:trash` can't find anything until those folders are indexed, which is separate work. This change makes the search say so.

## Fix

- **Search service** (`email_operators.rs`):
  - `has:` takes `attachments` as `attachment`.
  - `in:trash` and `in:spam` are views (`MailView::Trash`, `MailView::Spam`). A search in one is a contradiction, so it matches nothing, and leaving one out (`-in:trash`) changes nothing.
  - In the unified search they now go to Mail's operators, as `in:sent` does, rather than naming a channel or label called "trash".
- **Mail's search field** (`email-search-operators.ts`, `email-search-scope.ts`):
  - It reads the plural the same way; completions still offer only `has:attachment`.
  - `in:trash` and `in:spam` are recognized views. `parseEmailSearch` reports them as `unsearched` and keeps them in the query, which the service answers with nothing. The last `in:` naming a view or folder wins, as on the service, so `in:trash in:sent` searches Sent.
  - After `in:`, the suggestions no longer offer a label named Trash or Spam, which would now read as the folder; `label:` still offers it.
- **Empty state** (`EmailEmptyState.tsx`): for such a search it reads "Search doesn't reach Trash" (or Spam), with an Open Trash (or Open Spam) action that switches to that tab, on desktop and phone.
- **Shared fixtures:** `has:attachments`, `in:trash`, `in:Spam` and `-in:trash` are operators in Mail's fixture. `in:trash` and `in:spam` are Mail's, not typed operators, in the unified fixture.
- **Docs:** docs.macro.com's Search mail section, the SDK's search and email operator docs, the agent guide's Mail search, and the search service and email view AGENTS.md files.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/components/EmailEmptyState.test.tsx`
- `apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts`
- `apps/web/src/features/email-view/search/email-search-scope.test.ts`

## Prior art

_not recorded_
