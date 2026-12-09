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
source: enriched
---

# fix(sdk): search people with one ranked server request

[#10453](https://github.com/macro-inc/macro/pull/10453), merged 2026-11-12.

## Symptom

The SDK's people search made many requests and took about five seconds for a large address book. Its rankings could put unrelated addresses before teammates.

## Root cause

`macro.users.search` downloaded every contact ID, fetched names in sequential batches, and substring-matched email IDs on the client.

## Fix

The contacts service adds `GET /contacts/search` backed by a bounded query over the viewer, their contacts, and current teammates. The SDK uses that endpoint and the query ranks teammates and prefix matches first.

## How it was found

_not recorded_

## Prevention

`crates/contacts/src/outbound/repository/people_search/test.rs`, `crates/contacts/src/inbound/http/test.rs`, and `packages/sdk/tests/users.test.ts` cover ranking, the route, and the SDK.

## Prior art

None found.
