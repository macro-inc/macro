---
pr: 12336
title: "fix(email): find a tag named by an emoji or holding quotes with label:"
date: 2026-11-27
area: "email"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/view-shell/search-terms.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.test.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/email_operators/typed_operators.json"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): find a tag named by an emoji or holding quotes with label:

[#12336](https://github.com/macro-inc/macro/pull/12336), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

In Mail's search, `label:🔥` and `label:"Q3 Plan"` found nothing for a Macro tag named 🔥 or Q3 "Plan". Mail's `label:` and `in:` read a value only when it held a letter or digit, so an emoji-only name was searched as a word, and they matched a name exactly, which a typed term can't do when the name holds double quotes, since the search drops a term's quotes. The Search view's `tag:` had the same two gaps and fixed them in #12229; this applies its rules to Mail.

## Fix

- **Values:** `label:🔥`, `-label:🔥` and `in:🔥` are operators. A value counts with a letter, a digit or another non-ASCII character; ASCII punctuation alone (`label:-`) stays a word, as before. Text operators (`subject:`, `from:`, `to:`, `cc:`, `bcc:`) still need a letter or digit, since text is matched by its words.
- **Quoted names:** `label:"Q3 Plan"` finds a tag named Q3 "Plan". Tags and mailbox labels match with their phrase quotes left out.
- **The field:** it draws those terms as operators, and its label and tag rows now list names holding quotes (they were left out), match them as typed, and write them without their quotes (`label:"Q3 Plan" `). A name of ASCII punctuation alone is not offered, since nothing typed can reach it. It also drops curly quotes from a term as the service does, so `label:“Q3` lists the tag and a lone `label:“` stays an operator still being typed.
- **Docs:** the Search page's Mail notes, `docs/agent-guide/email.md` and the search service's `AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts`
- `apps/web/src/features/email-view/search/email-search-operators.test.ts`

## Prior art

_not recorded_
