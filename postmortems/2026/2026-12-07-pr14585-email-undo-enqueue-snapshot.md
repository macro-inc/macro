---
pr: 14585
title: "fix(email): capture restore state when queuing trash"
date: 2026-12-07
area: "email"
crates:
  - "web"
  - "graphql_cache_plugin"
  - "cache-wasm"
  - "cache-turso"
  - "soup-filter-cache-adapter"
paths:
  - "apps/web/docs/ios-releases.md"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/optimistic.ts"
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/tauri/graphql_cache_plugin/src/engine.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/background_writes.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/contention.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/mail.graphql"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test/soup.rs"
  - "crates/local_cache/cache_turso/src/storage/record_batch/test.rs"
  - "crates/local_cache/cache_wasm/src/shell.rs"
  - "crates/local_cache/cache_wasm/src/shell/test.rs"
  - "crates/local_cache/cache_wasm/src/shell/test/mail_projection.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/mail.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/mail/test/optimistic.rs"
  - "crates/local_cache/soup_filter_cache_adapter/src/mail/trash_restore.graphql"
  - "crates/local_cache/soup_filter_cache_adapter/src/mail/trash_restore.rs"
  - "docs/development/android.md"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: written
---

# fix(email): capture restore state when queuing trash

[#14585](https://github.com/macro-inc/macro/pull/14585), not merged.

## Symptom

Undo could wait several seconds for a trashed email to return after reloading Mail. In fixture rechecks, the phone median was 1.136 seconds and the slowest return was 13.875 seconds.

## Root cause

The only fallback pre-Trash cache read had a 250 ms budget. A large preceding cache write could delay it past that budget even though the row was present. The later Trash enqueue then installed its overlay without preserving the original membership. Undo correctly refused to predict from server-only rows and consequently waited for the restore response; the slowest observed restore request occupied 12.550 seconds of the return.

## Fix

Capture complete email membership for at most 32 requested threads in the existing generation-checked enqueue lock, before installing the Trash overlay. Return the optional snapshot only for a new queue UUID. The page accepts it before releasing the dispatch callback, under the same account session and confirmed owner generation, and fills only missing restore fields. It never marks those rows as previously rendered. Older hosts, incomplete records, and collisions keep the existing safe fallback. Older web bundles ignore the optional receipt from newer native hosts. This additive response field does not raise the native floor or require a store release. Shared worker scheduling and server operations are unchanged.

## How it was found

Fixture-only browser traces connected the missing prediction to a timed-out cache read and subsequent server wait. A regression that times out the earlier read fails against the original mailbox code and passes with the enqueue receipt. Native and browser worker tests exercise generation and queue-collision boundaries.

## Prevention

Regression coverage checks receipt delivery before dispatch, late-read rejection, account/generation fencing, existing restore-point preservation, earlier optimistic Done state, missing records and bounded batches. Native and browser tests verify the preimage before overlay installation and omit receipts on retries. N/2N tests measure the fixed-key query and call site, including pending-layer costs. Three native test calls and one browser test call were updated to supply a previously added optional task-dependency argument so these suites compile.

## Prior art

- [#13290](https://github.com/macro-inc/macro/pull/13290): restored membership must survive old server pages while respecting current negative cache decisions.
- [#13331](https://github.com/macro-inc/macro/pull/13331): release only the captured Trash holds after restore enqueue; preserve deferred revalidation.
- [#13690](https://github.com/macro-inc/macro/pull/13690): do not infer a cache prediction from server-only rows; require confirmed generation and preserve the no-prediction fallback.
- [#13682](https://github.com/macro-inc/macro/pull/13682): pending restored inbox membership must not erase subsequent Done.
