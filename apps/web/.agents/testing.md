# Testing

Running web unit tests, query and mutation tests, browser suites, and the
GraphQL cache test map. Details for
[`testing.md`](../../../.agents/rules/web/testing.md) (FE-55, FE-76 (testing),
FE-77 (testing), FE-78, FE-81). Whether to write a test, which file and layer,
and what not to write: the `writing-typescript-unit-tests` skill
([`SKILL.md`](../../../.agents/skills/writing-typescript-unit-tests/SKILL.md)).

## Run

- `bun run test [path]` from `apps/web` runs `vitest run --fsModuleCache
  --testTimeout=15000`. A file's path picks its project (`queries`,
  `graphql-cache`, `urql-solid`, `app`, …) and environment in `vitest.config.ts`.
- The `app` project runs in the `vmForks` pool: each file gets a VM-context
  jsdom window whose `window`/`location` are non-configurable. Fix a test that
  stubs them before adding it to `APP_DEFAULT_POOL`; that list is only for tests
  that must stub `window`, `location` or `gtag`, compare objects across realms,
  or load CommonJS packages a VM context can't link.
- On a stale `Cannot find module` after a rename, delete `.cache/vitest-modules`
  (`VITEST_MODULE_CACHE_DIR` in CI).
- A heavy lazily loaded module that the test reaches: `await import(...)` it at
  file top so collection pays the cold load, not a test's timeout. From
  `src/features/email-view/components/EmailEmptyState.connect.test.tsx`:

```ts
// The IMAP form loads lazily the first time it opens; loading it cold takes
// longer than findBy*'s one second, so load it once during collection.
await import('@core/email-link/ImapConnectDialog');
```

## Query and mutation tests

- New `QueryClient` per test with retries off; `client.mount()` when focus or
  reconnect matter; `unmount()` and `clear()` after. Inject the client and a
  service port instead of `vi.mock` (FE-76 (testing)), and run the creator under
  `createRoot` disposed by `onTestFinished`. From
  `src/features/crm/queries/has-pipelines.test.ts`:

```ts
const storage = { listCrmPipelines: async () => ok(shared) };
beforeEach(() => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false /* … */ } } });
  client.mount();
});
function hasPipelines(teamId: Accessor<string | undefined>) {
  return createRoot((dispose) => {
    onTestFinished(dispose);
    return createHasPipelines({ storage, client }, teamId);
  });
}
```

- Code bound to the module-scope `queryClient` (`src/lib/queries/client.ts`):
  mock that module with a fresh retry-off client and the service client; that is
  the two boundary mocks. Mount real hooks with `mountEmailMutation`
  (`src/lib/queries/email/tests/mutation.tsx`), as
  `src/lib/queries/notification/tests/agent-session-settings.test.ts` does.
- Hand out server answers one at a time with pending promises the test resolves
  (`heldServer()` in that file) to test ordering: overlapping writes, an earlier
  failure under a later choice, a refetch that starts before a mutation.
- Assert the cache, not mock calls (FE-78): the optimistic value before the
  answer, the rollback after a failure, the later choice surviving an earlier
  failure, the error reaching the caller.
- Solid signals update synchronously: assert right after a write. Use
  `vi.waitFor` only for work the test can't await, and fake timers
  (`vi.useFakeTimers`, `vi.advanceTimersByTime`) for polling and debounce
  (`src/lib/queries/visible-refresh.test.ts`), never sleeps (FE-77 (testing)).
- Seed with `client.setQueryData` on keys from `keys.ts`.

## Browser suites (FE-81)

- Add specs to an existing suite under `tests/`: `email-e2e/`, `channels-e2e/`,
  `functional/` (cache, optimistic mutations), `engines/pptx/`, `ui/{auth,onboarding,database,i18n}`.
  Run its `just test-*-browser` recipe (commands in [`AGENTS.md`](../AGENTS.md#commands))
  or, inside the Nix shell, `env -u LD_LIBRARY_PATH bunx playwright test --config <suite>/playwright.config.ts` as the recipes do. Otherwise verify in
  the running app (`just run_local`, `local-preview` skill).
- Existing `src/**/browser-test/` folders are migration exceptions listed in
  `checks/checks/python/web_browser_test_layout.py`. Test Vite configs: no
  `resolve.alias` / `resolveId` module substitution.
- `just test-functional` builds a production-like bundle and serves it with
  `vite preview`; fixtures relying on dev-only behavior fail there. CI sets
  `FUNCTIONAL_TEST_WORKERS` and retries once; locally one worker, no retries.
- On Linux hosts with flapping interfaces (`net::ERR_NETWORK_CHANGED`), run Vite +
  Playwright through `tests/view-parity/isolated-network.sh ""` (or explicit ports
  for stack suites), or `bwrap --dev-bind / / --unshare-net`.
- Nix browsers: set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH`, and
  `PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH` (or `bunx playwright install webkit`) for WebKit.

Isolated fixtures:

- Call `initializeLexical()` before mounting a Lexical editor so decorator nodes
  use the app's renderer registry.
- Set `data-touch-device` on the root and call `applyTheme(id)`; `data-theme-light`
  alone applies no tokens.
- Include the app's viewport `<meta>` and assert the CSS viewport width for phone
  layouts; emulation can keep a desktop layout viewport.
- Keep fixture Vite caches apart from a native preview running alongside.
- Cache fixtures mount `useSyncLoginCookie`, serve fresh identity and CRM
  access-proof responses, preserve the source generation on direct cache writes,
  and include `cacheSessionExchange` in controlled urql clients.

## GraphQL cache

Model-based property tests run generated operations against the real cache and a
simpler reference model, and compare every observable state (optimistic flashes,
stale subscribers, unrelated-field notifications), not only the settled value.

| Boundary | Test | Invariant |
| --- | --- | --- |
| Rust engine | [model_fuzz.rs](../../../crates/local_cache/cache_core/tests/model_fuzz.rs) | Every visible result equals committed data plus pending edits in order; rejection removes only its edit; queue order survives restart. |
| Turso filesystem | [model_fuzz.rs](../../../crates/local_cache/cache_turso/tests/model_fuzz.rs) | Eviction, queue order, optimistic rebase and restart agree with the model on real database files. |
| Transaction failures | [optimistic_atomicity.rs](../../../crates/local_cache/cache_turso/src/storage/test/optimistic_atomicity.rs) | A failed write at any checkpoint changes no durable or visible state; a retry after reopen succeeds. |
| Solid live queries | [live-query.fuzz.test.ts](../src/lib/graphql-cache/exchange/live-query.fuzz.test.ts) | Subscribers converge, retained rows keep identity, single-field edits notify only that field. |
| Async query reader | [document-query-reader.test.ts](../src/lib/graphql-cache/exchange/document-query-reader.test.ts) | An older reply never publishes over an accepted newer revision; invalidated reads can't resurrect a view. |
| Response shape | [live-query.test.ts](../src/lib/graphql-cache/exchange/live-query.test.ts) | Retained proxies keep entity identity; conflicting patches reject atomically; 1,000-row notification-cost tests. |
| Exchange and Solid adapter | [normalized-cache-exchange.test.ts](../src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts) | A successful response retries local settlement without another request; old storage generations can't settle new transactions. |
| Mutation coverage | [mutation-coverage.test.ts](../src/lib/queries/mutation-coverage.test.ts) | Every mutation document declares optimism or an authoritative/inactive policy; resolver declarations can't drift from registration. |
| Project adapters, mentions | [projects.test.tsx](../src/features/projects/projects.test.tsx), [mentions.test.tsx](../src/lib/queries/agent-session/mentions.test.tsx) | Stable lookups don't vanish as siblings mount; disabled or denied identities stay hidden. |
| Rename, initiative transport | [rename.test.tsx](../src/features/entity/queries/rename.test.tsx), [initiative.test.ts](../src/lib/service-clients/service-storage/initiative.test.ts) | Failed optimistic names don't linger; queued responses are acknowledgements; domain error codes survive settlement. |
| Project creation, task assignment | [create-project.test.ts](../src/features/projects/queries/create-project.test.ts), [project-sources.test.ts](../src/features/projects/queries/project-sources.test.ts) | Old operations can't publish into a replacement cache; per-task failures are kept. |
| Coordinator catch-up | [coordinator-cache-changes.test.ts](../src/lib/graphql-cache/worker/coordinator-cache-changes.test.ts), [parking.browser.e2e.ts](../src/lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts) | One broad refresh per drained batch with all writes kept; old revisions never cross epochs. |
| Mail membership | [reconciliation.rs](../../../crates/local_cache/soup_filter_cache_adapter/src/mail/test/reconciliation.rs), [mail-reconciliation.browser.e2e.ts](../src/lib/graphql-cache/worker/browser-test/mail-reconciliation.browser.e2e.ts) | Contradicted facts stop matching without deleting threads; backfill gaps aren't negative evidence, nor is a gap queued writes explain (a pending mark-read doesn't keep a row the page left out; a pending Undo of an archive does). |
| Mail render transitions | [mail-flicker.browser.e2e.ts](../src/lib/queries/soup/graphql/browser-test/mail-flicker.browser.e2e.ts) | Repaired revisits show exactly the server IDs at every row change, not only at the end. |
| Refresh ordering | [trailing-refetch.test.ts](../src/lib/queries/trailing-refetch.test.ts) | A change during a pending read gets a trailing read; disposed owners stop. |
| Cache handover | [checker/README.md](../src/lib/graphql-cache/checker/README.md) | No page loses its cache or a queued write; one engine holds the database; every request settles. |

- The shared Rust oracle ([optimistic_model.rs](../../../crates/local_cache/cache_core/tests/support/optimistic_model.rs))
  uses plain document lists and pending edits, never the cache's own
  normalization or reads, to build expected results.
- Frontend tests use Solid's browser build and check both the immutable result
  and the live reactive objects: one can be right while the other is stale.
- Keep named regression and structural-cost tests beside generated ones; turn
  each minimized counterexample into a named test.

Run (Rust from repo root, Vitest from `apps/web`):

```sh
nix develop --command env -u SQLX_OFFLINE cargo test -p cache-core
nix develop --command env -u SQLX_OFFLINE cargo test -p cache-turso
nix develop --command bunx vitest run src/lib/graphql-cache src/lib/urql-solid src/lib/queries/properties \
  src/lib/queries/soup/graphql/create-predicate-query.test.ts src/lib/queries/soup/create-keyed-projection.test.ts
```

Larger reproducible runs:

```sh
nix develop --command env -u SQLX_OFFLINE PROPTEST_CASES=2048 PROPTEST_RNG_SEED=20261004 cargo test -p cache-core --test model_fuzz
nix develop --command env -u SQLX_OFFLINE PROPTEST_CASES=256 PROPTEST_RNG_SEED=20261004 cargo test -p cache-turso --test model_fuzz
nix develop --command env CACHE_FUZZ_RUNS=2000 CACHE_FUZZ_SEED=20261004 bunx vitest run src/lib/graphql-cache/exchange/live-query.fuzz.test.ts src/lib/graphql-cache/exchange/live-query.test.ts src/lib/graphql-cache/exchange/document-query-reader.test.ts
```

- Proptest persists failing seeds in `model_fuzz.proptest-regressions`; commit it.
- Replay fast-check with `CACHE_FUZZ_SEED=<seed>` and the original
  `CACHE_FUZZ_RUNS`; the Solid model also takes `CACHE_FUZZ_PATH=<path>`.

Confidence boundaries:

- Generated over supported schema shapes, not arbitrary GraphQL documents.
- Fault tests cover the adapter's transaction checkpoints, not power loss at
  every I/O; an uncertain commit retires the adapter until recovery.
- The Solid property test starts at the query-patch boundary, not across the
  worker/WASM transport.
- Entity reuse needs selected `id` and concrete `__typename`; without them
  snapshots replace entities. Aliases named `constructor`, `prototype` or
  `__proto__` fall back to whole-result replacement.
- A storage reset reported with `queue: reset` discards a retained server
  response; late replies from the old generation are fenced.
- Settlement retry is not exactly-once network execution: non-idempotent server
  mutations need idempotency keys or reconciliation.
- Filter membership and order need a supported query plan or membership recipe;
  property tests don't prove arbitrary server filters can be kept locally.
- Full coverage also needs cross-tab browser checks of optimistic edits and
  rollback with delayed responses ([task verification](../../../docs/agent-guide/tasks.md)),
  storage-failure and worker-takeover tests against the real adapters, and
  longer rotating-seed runs. Defaults: 256 proptest and 250 fast-check cases.
