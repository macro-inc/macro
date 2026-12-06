---
pr: 14037
title: "fix(document_storage_service): read the external chat Redis test's URL from REDIS_URL"
date: 2026-12-05
area: "document_storage_service"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/src/external_chat/test.rs"
severity: internal
source: written
---

# fix(document_storage_service): read the external chat Redis test's URL from REDIS_URL

[#14037](https://github.com/macro-inc/macro/pull/14037), merged 2026-12-05.

## Symptom

`redis_enforces_the_shared_budget_without_affecting_another_user` failed to connect on any machine without a Redis on `127.0.0.1:6379`, such as one whose test Redis is a private or per-stack container on another port.

## Root cause

The test opened `redis://127.0.0.1:6379/` directly instead of reading `REDIS_URL`, the variable the other Redis tests use to find a private Redis.

## Fix

The test reads `REDIS_URL` through `macro_env_var::maybe_env_var!`, as the `session_login` and `macro_cache_client` auth tests do, and falls back to the CI Redis on 6379.

## How it was found

Running the service's tests on a development machine whose Redis is not on 6379.

## Prevention

None added. New Redis tests should copy the `maybe_env_var! { struct RedisUrl; }` block from an existing Redis test instead of writing an address.

## Prior art

- [#9909](https://github.com/macro-inc/macro/pull/9909) introduced the `REDIS_URL` pattern in the `macro_cache_client` and `authentication_service` Redis tests; this test predates copying it.
- [#437](https://github.com/macro-inc/macro/pull/437) (`postmortems/2025/2025-12-03-pr437-remove-hard-coded-test-stripe-price-id.md`): another hard-coded test value moved to configuration.
