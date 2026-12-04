---
pr: 12045
title: "fix(search): match and return labels only in the searcher's own inboxes"
date: 2026-11-24
area: "search"
crates:
  - "opensearch_client"
  - "search_service"
paths:
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/model.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email/test.rs"
  - "crates/search_service/src/api/search/simple/filter.rs"
severity: user-facing
source: backfilled
---

# fix(search): match and return labels only in the searcher's own inboxes

[#12045](https://github.com/macro-inc/macro/pull/12045), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The email index stores each message's label names, and a label condition was a plain match on those names. When a search reaches threads shared with the caller, `label:`, `in:<name>`, `include_labels` and `exclude_labels` were matched against the owner's own labels. A reader could therefore tell which shared threads the owner had labeled, for example by searching `label:hiring`. Separately, every email hit came back with its message's label names, whoever's inbox it was in. New cases in the email operator search tests fail on main for both.

## Fix

**Approach.** The unified email search takes `label_link_ids`: the inboxes whose labels the caller may read, meaning their own and the ones they manage. The search service fills it from the inboxes the search already reaches. A label matches a message only when the message is in one of those inboxes. This covers label conditions, `include_labels` and `exclude_labels`, and goes through one helper (`carrying_labels`). A hit from any other inbox comes back with empty `labels`. The stripping runs on the unified search's results, which every email search path goes through (`/search`, `/search/simple`, the internal route the AI tools and routines use).

**Tags.** The tag half of a label condition is unchanged. It matches the caller's own tag options, which are theirs on any thread.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/email_operators.rs`

## Prior art

_not recorded_
