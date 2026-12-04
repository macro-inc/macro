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
source: backfilled
---

# fix(people): rank people you message above name-matched strangers

[#11184](https://github.com/macro-inc/macro/pull/11184), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Personal people search ranked by name match before relationship. Typing a
teammate's first name in a document, project or call Discussion listed
accounts whose whole name equals the query, which the viewer had never talked
to, above the teammate they message every day. Policy 5 put every exact full
name above every word-prefix match, and recency only ordered rows inside a
tier, so no amount of conversation could lift the teammate.

## Fix

- `subsequence_match::names` classifies an exact first name as `Exact`.
- `cache-core` `NameSearchRead` maps each stage to a pair of priorities, one
  for messaged rows and one for the rest. No new fact is stored:
  `PersonFacts` and the transport are unchanged.
- The indexed Turso reader keeps its rank keys and projection, so there is no
  rebuild. Within one stage the keys already sort messaged rows (time > 0)
  before unmessaged ones, so only the cross-stage bounds change:
  - `skip_stage` uses the stage's messaged priority.
  - `can_stop_at` bounds the rest of a stage by the time decoded from the
    current key.
  - `after_key` holds for a cursor stopped in either group of the stage.
  - The exact-name seed is a range on the full-name fact, from the query
    (inclusive) to the query followed by `!`, the byte after a space
    (exclusive). It holds the full name and every `query <rest>` name, so
    first names stay an index seek; the core recheck drops the few other names
    in the range.
- `PEOPLE_POLICY_VERSION` is 6. Cursors fingerprint it, so a continuation from
  before the upgrade restarts at page one.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/contacts/directory.test.ts`
- `crates/client/cache-turso/tests/common/people.rs`

## Prior art

_not recorded_
