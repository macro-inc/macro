---
pr: 10453
title: "fix(sdk): search people with one ranked server request"
date: 2026-11-12
area: "sdk"
crates:
  - "contacts"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-dcdbfa85ad0177f3f57ef4fcafabb25018794534307167aa4a6969f072c40acd.json"
  - "apps/web/src/lib/service-clients/service-contacts/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-contacts/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-contacts/generated/schemas/searchPeopleParams.ts"
  - "apps/web/src/lib/service-clients/service-contacts/generated/schemas/searchPeopleResponse.ts"
  - "apps/web/src/lib/service-clients/service-contacts/generated/schemas/searchedPerson.ts"
  - "apps/web/src/lib/service-clients/service-contacts/generated/schemas/searchedPersonName.ts"
  - "apps/web/src/lib/service-clients/service-contacts/openapi.json"
  - "crates/contacts/AGENTS.md"
  - "crates/contacts/src/domain/models.rs"
  - "crates/contacts/src/domain/models/people.rs"
  - "crates/contacts/src/domain/models/people/test.rs"
  - "crates/contacts/src/domain/ports.rs"
  - "crates/contacts/src/domain/service.rs"
  - "crates/contacts/src/inbound/http.rs"
  - "crates/contacts/src/inbound/http/test.rs"
  - "crates/contacts/src/outbound/repository.rs"
  - "crates/contacts/src/outbound/repository/people_search.rs"
  - "crates/contacts/src/outbound/repository/people_search.sql"
  - "crates/contacts/src/outbound/repository/people_search/fixtures/people_search.sql"
  - "crates/contacts/src/outbound/repository/people_search/test.rs"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/contacts/index.ts"
  - "packages/sdk/generated/contacts/sdk.gen.ts"
  - "packages/sdk/generated/contacts/types.gen.ts"
  - "packages/sdk/specs/contacts.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "packages/sdk/src/entities/users/namespace.ts"
  - "packages/sdk/src/utils/verbs.ts"
  - "packages/sdk/tests/users.test.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): search people with one ranked server request

[#10453](https://github.com/macro-inc/macro/pull/10453), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`macro.users.search` downloaded every contact id, then resolved names 100 ids at a time, one request after another: 127 requests and about 5 s for a user with 12.7k contacts. It then substring-matched email ids, so unrelated addresses outranked teammates.

## Fix

- New authenticated route `GET /contacts/search?query=&limit=` in the contacts service (inbound route → `PeopleSearchService` → `PeopleSearchRepository`), one bounded SQL query over the viewer's own contacts, themself and their current team's members. Ranked teammates first, then names or email local parts that start with the query, then substring matches. `limit` defaults to 20 and is capped at 50 (0 is a 400); a query under two characters returns nobody; over 512 bytes is a 400. Each result carries `userId`, `name`, `isTeammate` and `isAgent`. Per-user rate limited like `POST /contacts`.
- Spans `contacts.directory.people_search` (service) and `contacts.people_search.read` (repository) record limit, query byte length, result count and outcome, never the query text or emails.
- `macro.users.search(query)` keeps its signature and makes that one request, returning `User` handles in the server's order (at most 20), seeded with each name and agent flag. The full `GET /contacts` list is no longer called by the SDK (coverage exclusion).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/users.test.ts`

## Prior art

_not recorded_
