---
pr: 982
title: "fix(crm): keep teammates' open views in place when a record is made private"
date: 2026-12-11
area: "crm"
crates:
  - "web"
  - "soup_filter_cache_adapter"
  - "cache-core"
  - "cache-wasm"
  - "graphql_cache_plugin"
paths:
  - "apps/web/docs/ios-releases.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/queries/remote-edits.test.ts"
  - "apps/web/src/features/crm/queries/remote-edits.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/lib/graphql-cache/authority.ts"
  - "apps/web/src/lib/graphql-cache/generation-mirror.test.ts"
  - "apps/web/src/lib/graphql-cache/generation-mirror.ts"
  - "apps/web/src/lib/queries/crm-cache-scope.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "apps/web/src/lib/queries/persistence.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-boot.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-cache.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-cache.ts"
  - "apps/web/tauri/graphql_cache_plugin/src/engine.rs"
  - "apps/web/tests/functional/crm-record-privacy.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "crates/local_cache/cache_core/src/engine.rs"
  - "crates/local_cache/cache_core/tests/sync/edits.rs"
  - "crates/local_cache/cache_core/tests/sync/fence.rs"
  - "crates/local_cache/cache_wasm/src/shell.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/permissions.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/permissions/test.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "docs/architecture/graphql-cache.md"
severity: user-facing
source: written
---

# fix(crm): keep teammates' open views in place when a record is made private

[#982](https://github.com/macro-inc/macro-internal/pull/982).

## Symptom

When a teammate made a CRM record private, every other member's open CRM views reloaded, even after #943 narrowed the retirement to keep shown queries while they read again.

## Root cause

A higher `visibility_revision` for a member still on the team was treated as a reason to throw cached CRM data away: the cache owner cleared its store and the page retired its queries. That stood in for removals the server didn't send (#968 now sends them). Documents never clear when one is unshared; their rows leave through the Soup `Deleted` sent to former accessors.

## Fix

A same-team revision advance now only records the revision: no store clear, no retirement, no cancel or refetch. #943's visibility retirement is removed; the denial and team-change retirement is unchanged. On a removal the client drops the closed reads of the record and takes a removed person out of cached Team lists in place, through a reader that lives as long as the query client, so opening the record again reads the server and shows the unavailable screen. A deletion the server reports now fences its records from sync runs in the same step, as an invalidation does: the store clear used to supersede those runs, and without it a page read before the removal could write the record back.

## How it was found

Reported while rolling out private CRM records: a teammate making a record private reloaded everyone's open CRM views.

## Prevention

The engine and web authority tests expect a same-team revision advance to keep the generation and retire, cancel and refetch nothing, and fail on the old rule. Reader tests expect a removed person to leave an open Team list without a read and closed copies to be dropped. An engine test expects a reported deletion to stay deleted against a sync page read before it, and fails without the fence. Functional tests on desktop and phone keep a record in place when another record is made private, turn an open record unavailable in place, and open a record made private while closed without painting its old copy; those last fail without the drop.

## Prior art

- [#943](https://github.com/macro-inc/macro-internal/pull/943): kept shown queries through a visibility retirement; this removes the retirement.
- [#636](https://github.com/macro-inc/macro-internal/pull/636): added the clear on a revision advance; [#837](https://github.com/macro-inc/macro-internal/pull/837) fixed its repeat-proof loop, kept here.
- [#13038](https://github.com/macro-inc/macro/pull/13038): documents tell former accessors with a `Deleted`, the precedent followed here.
- [#968](https://github.com/macro-inc/macro-internal/pull/968): sends the CRM removals this relies on.
- [#923](https://github.com/macro-inc/macro-internal/pull/923) and [#14001](https://github.com/macro-inc/macro/pull/14001): earlier fixes for views remounting on cache authority changes, each for one trigger.
