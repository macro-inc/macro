---
pr: 11184
title: "fix(people): rank people you message above name-matched strangers"
date: 2026-11-18
area: "people"
crates:
  - "cache-core"
  - "cache-turso"
  - "cache-wasm"
  - "client"
  - "subsequence_match"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/scripts/generate-cache-people-schema.ts"
  - "apps/web/src/lib/graphql-cache/people/generated.ts"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "crates/client/README.md"
  - "crates/client/cache-core/AGENTS.md"
  - "crates/client/cache-core/src/people.rs"
  - "crates/client/cache-core/src/people/name_search.rs"
  - "crates/client/cache-core/src/people/name_search/reader.rs"
  - "crates/client/cache-core/src/people/name_search/reader/test.rs"
  - "crates/client/cache-core/src/people/name_search/test.rs"
  - "crates/client/cache-core/src/people/schema.json"
  - "crates/client/cache-core/src/people/schema.rs"
  - "crates/client/cache-turso/AGENTS.md"
  - "crates/client/cache-turso/src/storage/name_search/sql.rs"
  - "crates/client/cache-turso/src/storage/name_search/test.rs"
  - "crates/client/cache-turso/tests/common/people.rs"
  - "crates/client/cache-wasm/AGENTS.md"
  - "crates/subsequence_match/AGENTS.md"
  - "crates/subsequence_match/src/names.rs"
  - "crates/subsequence_match/src/names/test.rs"
  - "docs/agent-guide/navigation.md"
  - "docs/design/contact-name-search-proposal.md"
  - "docs/design/disk-backed-contacts.md"
severity: user-facing
source: enriched
---

# fix(people): rank people you message above name-matched strangers

[#11184](https://github.com/macro-inc/macro/pull/11184), merged 2026-11-18.

## Symptom

A teammate's first name could rank below strangers whose complete name matched, even when the viewer regularly messaged the teammate.

## Root cause

People search policy 5 ranked name tier globally and used interaction recency only within each tier.

## Fix

Use policy 6 to prioritize existing conversations among word-start matches. Treat an exact first name as exact for single-term queries, keep literal contains later and accept older native policy answers.

## How it was found

_not recorded_

## Prevention

Update ranking and compatibility coverage in `crates/client/cache-core/src/people/name_search/test.rs`, `cache-turso/src/storage/name_search/test.rs`, `subsequence_match/src/names/test.rs` and `lib/queries/contacts/directory.test.ts`.

## Prior art

None found.
