# graphql-cache

On-device normalized GraphQL cache host (browser worker / native Tauri),
session generation fencing, people index, and durable mutation queue.

## Gotchas

- **Authority clears:** Announce one as a storage reset that preserves the
  queue, so refill listeners restart without interrupting claimed writes; keep
  the existing native command contract for OTA bundles.
- **Generation fencing:** Capture the owner generation before HTTP or
  subscription dispatch and pass it through every content write
  (`cacheRequestStamp`); never stamp already-fetched data with a newer
  generation.
- **Retiring host & hidden tabs:** Forward `CacheHost` capabilities through the
  retiring host on each call. Defer hidden-tab cache refreshes via
  `createVisibleRefresh` / `createHiddenDeferral`, and never retry an uncertain
  optimistic enqueue over network fallback.
- **Mutation queue & Web Lock leases:** Route queue telemetry through
  `exchange/mutation-queue-telemetry.ts` (`graphql.mutation_queue.*` keyed by
  `mutation_queue.item_id`). Release the holder's Web Lock
  (`exchange/mutation-queue-owner.ts`, also used by the email send dispatcher)
  on `pagehide` so pages stay bfcache-eligible; claim under a new owner after
  restore and fence every release by owner and generation.

## Checks

- Regenerate `CacheHost.people` contracts: `bun run gen-cache-people-schema --rust`
  (from `apps/web`).

## Related

- [Cache design](../../../../../docs/design/graphql-normalized-cache-plan.md) ·
  [`crates/local_cache`](../../../../../crates/local_cache/README.md) ·
  [Tauri plugin](../../../tauri/graphql_cache_plugin/AGENTS.md) ·
  [cache tests](../../../.agents/testing/graphql-cache.md)
