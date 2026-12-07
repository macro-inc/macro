# Reactivity, data, and architecture reference

On-demand detail for the path-scoped rules
[`architecture.md`](../../../.agents/rules/web/architecture.md),
[`solid.md`](../../../.agents/rules/web/solid.md),
[`libraries.md`](../../../.agents/rules/web/libraries.md), and
[`data.md`](../../../.agents/rules/web/data.md). The rules hold the invariants;
this page holds the full contracts, the reasons, and the incidents behind them,
keyed by rule ID. Read the rule first.

## Architecture

The [layered feature architecture](../../../docs/architecture/frontend-features.md)
is the long-form source for FE-33: layer responsibilities, narrow reference
exceptions, adoption, and review.

- **FE-18** Routing through a package's own barrel adds indirection and invites
  circular dependencies.
- **FE-31** `stringToItemType` (`@service-storage/client`) is the one owner of
  entity-type spellings: email threads alone are stored as `email`, `thread`,
  and `email_thread`. Each service has its own `EntityType` enum, so parse
  with `parseEntityType` (properties) or type the source rather than casting:
  `as EntityReference['entity_type']` let `AGENT_SESSION` crash the property
  editor. ast-grep `ts-no-item-type-cast` and `tsx-no-item-type-cast` catch
  `as ItemType`, `as EntityType`, and `as EntityReference['entity_type']`.
- **FE-33** An app-facing entry point constructs real adapters and supplies the
  provider; missing provider setup fails clearly. Meaningful reactive decisions
  depend on narrow feature sources, not concrete query adapters or raw clients.
  Adapters implement those contracts using existing query/cache
  infrastructure; Solid accessors and ownership remain part of the reactive
  foundation. Per-host behavior belongs in callback props, and flags gate
  mounting outside the capability contract. Keep data availability in source
  adapters and presentation decisions in primitives; avoid interfaces with no
  independent behavior to protect. Controllers receive only their named
  capabilities; production environments and presentation wiring stay in
  views. Reuse query/mutation infrastructure rather than adding a generic
  async wrapper. Keep request failures distinct from errors after a
  successful write, and require promises when callers depend on completion.
  Use view-state unions when the use case has distinct states; small helpers
  can return accessors. Test feature behavior through injected capabilities,
  with shared helpers in `tests/`. Use fake sources for primitive unit tests
  and fake clients for adapter tests, retaining integration coverage of both.
  Activity still has combined context/production wiring, raw-client
  injection, and UI/import-side-effect stubs; these are documented migration
  gaps. Each `ts-/tsx-feature-*` ast-grep rule (`feature-core-pure`,
  `feature-components-presentational`, `feature-data-no-ui`,
  `feature-layers-use-context`) covers only the feature paths in its `files`
  list. Separate production composition and source-contract inversion still
  require explicit review; the rules do not enforce them.
- **FE-34** The legacy block state system is not state management for new or
  refactored surfaces. Descendants and reusable components receive identity,
  permissions, state, and lifecycle owners through feature contexts or props.
  If shared code needs an owner or other host capability, expose it through
  the owning surface context instead of borrowing `BlockContext`.
- **FE-56** Covers `invoke`, `listen`, `addPluginListener`, `unregister`, and
  plugin wrappers: native resources are often gone at teardown, so the call
  rejects. `UnlistenFn` is typed `() => void` but returns the unlisten IPC
  promise, which the floating-promise lint can't see; for a pending listener
  use `fireAndForget(unlistenPromise.then((fn) => fn()), surface)`. A throwing
  channel `onmessage` handler stalls every later message on that channel. The
  ast-grep rule also catches IPC chains returned from an `onCleanup` arrow;
  unlisten calls still need review.

## Solid

- **FE-10** When setting focus or selection should also clear another stop,
  blur a control, or scroll, put that work in the setter (or a named helper
  it calls) so the action is explicit at the call site, not in a distant
  `createEffect(() => { if (signal()) sideEffect() })`.
- **FE-13** `fireAndForget` (`@core/util/fireAndForget`) reports a rejection
  through `Telemetry.error`, except a page navigating away from its cache work
  (`isCacheNavigationCancellation`, which other cache error reporters share).
  When a failure needs recovery (reset state, show the feature's existing
  toast), catch it where the work starts. `void` never marks a promise
  handled, because whether a promise can reject isn't visible in its type.
  Call `cancelQueries`, `invalidateQueries`, `refetchQueries`, `resetQueries`,
  `prefetchQuery`, and `prefetchInfiniteQuery` bare: they can't reject without
  `throwOnError`. The oxlint rule runs with `ignoreVoid: false` in
  `bun run lint:oxlint` from the repository root, `just check`, and CI;
  `ts-no-expression-void` bans `void` outside a statement (`() => void p()`),
  where the lint can't see the promise.
- **FE-58** A prop that looks like a plain string often reaches you from an
  accessor that rereads the whole editor state, and a fresh `options` array
  makes a Kobalte `Select` re-assert its selection and call `onChange` again.
  See `setReminderMinutes` and `setField` in
  `create-calendar-event-form-controller.ts`: without memo identity and
  no-op setters, the control's answer edits the state that produced it and
  the loop ends only in a stack overflow that takes the app down.
- **FE-59** Observers, timers, and listeners run without a Solid owner:
  `onCleanup` there never runs, and computations created there, including the
  memo behind a `cond && value` prop read, are never disposed.
  `onElementConnect` runs its callback under the caller's owner; register
  cleanup for setup-time resources (plugins, debounced saves) at setup, not in
  that callback. A query or mutation hook called after an `await` or in a
  handler leaves computations that can join the reactive graph of mounted
  views, keeping them alive after they close, and an observer that keeps the
  mutation cached for the session. Running it with
  `queryClient.getMutationCache().build(...).execute(...)` from module-scope
  options leaves no observer, as `recordHistoryView` in `queries/history` does.
  The reverse holds too: a module-level cache that outlives views makes its
  signals at module scope or under `createRoot(..., null)`, not during the
  read that first needs them. Solid's dev build records the current owner on
  each signal, so the user-name cache kept the first reader of each name
  alive after its tab closed (`untrack` clears the listener, not the owner).
- **FE-75** "Large" means thousands of rows, or rows with nested arrays. A
  query result is a store proxy, so every field read in a tracked scope
  creates a signal: walking a 14,700-channel list tracked held about seven
  times the list's own memory. Reading `query.data` still tracks the result
  being replaced, which is every update of a query without `reconcile`. A
  `reconcile` query updates rows in place without replacing `data`, so an
  unwrapped walk would miss them: keep its reads tracked, or read
  `querySnapshot(query.data)` from `@graphql-cache/exchange/live-query`. For a
  normalized-cache result that is an immutable snapshot keeping each
  unchanged row's object across results, so a reader compares rows by
  identity; for any other result it is the value itself (Soup copies an
  uncached result with `serverSnapshot`). Soup mappers take only plain
  records (`plainSoupRecord`).
- **FE-77** If the update disposing an owner left a memo out of date, reading
  it re-runs that owner in the middle of its disposal, which runs the same
  cleanups again, even under `untrack`. Lexical calls a root listener once
  more as it unregisters it, so stop such a listener before unregistering it
  (`searchOperatorHighlights`).
- **FE-80** A standalone union with no timers, cancellable work, per-phase
  resources, or overlapping events (open or closed, the selected tab) stays a
  plain signal.
- **Children and props:** repeated `props.children` reads can recreate
  components. Solid's `mergeProps` falls back to the spread value when a prop
  is overridden with `undefined`.
- **Hooks in JSX props:** Solid compiles `source={useX()}` into a getter, so
  every read of `props.source` runs the hook again and starts a new query, and
  a context hook read from a handler or after an `await` throws for lack of an
  owner (`id={useBlockId()}` broke deleting a project on touch).
- **Unguarded `query.data`:** a pending query suspends the caller's nearest
  `<Suspense>`, which detaches and re-attaches that whole subtree: a blank
  flash, lost scroll position, remounted editors. An `isLoading` check is not
  enough, because a disabled or paused query is pending without loading.
  Every other query field is a plain store read and is safe. `createMemo`
  runs immediately, so a guard inside a `<Show>`/`<Match>` further down does
  not help. This has blanked the calendar grid twice: see `focusTarget` in
  `src/features/block-calendar/CalendarBlockAdapter.tsx` and
  `useSystemSkillsQuery`. `queryReadyGate` lives in `src/lib/queries/gate.ts`.
- Cheap derivations (`() => a() + b()`) need no `createMemo` regardless of
  subscriber count. Use arrays for small selections and reactive collections
  for keyed data instead of a `Set` or `Map` in a signal.

## Libraries

The libraries rule applies across `apps/web` and `packages/` except
`packages/sdk` and the Bun and Worker services under `services/`.

- **FE-35** `.otherwise` is for open domains: arbitrary strings, error codes,
  and any payload from a Tauri plugin, worker, or the network, whose sender
  ships separately so `.exhaustive()` would throw on an unknown shape. A
  payload typed by a closed union you still want checked (a generated service
  enum, a message union, persisted data) uses
  `.exhaustive((unknown) => fallback)`, which keeps the compile-time check.
  Read paths fall back to an empty or unknown value; write paths and request
  handlers fail the operation (`err`, a rejected mutation, an `ok: false`
  reply) instead of sending or reporting a default. Bare `.exhaustive()` is
  for closed, client-built values. The ast-grep rule covers wire adapters,
  service clients, transports, workers, and SDK event hydrators.
- **FE-36** After `if (r.isErr()) return ...`, read `.value`. Enter from
  throwing code with `ResultAsync.fromPromise` or `fromThrowable`, or
  `catchToResult` for legacy `ResultError`.
- **FE-79** Keep handlers free of Solid, timers, and queries (move the table
  to its own module once it grows). `createSolidMachine` (from
  `@macro-inc/machine/solid`) is disposed by its Solid owner; outside an
  owner, call `dispose()`. Read `state()` or `matches(tag)` and send events
  with `dispatch`. A `scopes` entry returns its cleanup if it has one;
  commands run by `execute`. Wrap a scope in `solidScope` only when it needs
  Solid computations or context: configure it under the owner whose context
  it needs and register its cleanup with `onCleanup`. The core
  `createMachine` runs the same options without Solid. Model on
  `apps/web/src/features/channel/Channel/target-message.ts` and
  `create-target-message-controller.ts`.
- **FE-45** `@tanstack/solid-virtual` serves the redesigned Chat sidebar's
  nested, scroll-aware lists; `makePersistedState` lives in
  `src/lib/persistence`.
- **FE-46** `effect` is allowed only in `lib/graphql-cache/worker/**`,
  `lib/queries/soup/backfill.ts`, and `lib/queries/soup/sync/stream.ts`, and
  never in a module that uses neverthrow. `@tanstack/pacer` provides
  `AsyncBatcher` and `Queuer` for request coalescing; `deepEqual` is in
  `@core/util/compareUtils`.
- **FE-76** The root `typescript` export has no compiler API. `typescript/async`
  is for Bun because the sync API can't use Bun's pipes. Import `typescript6`
  (`npm:typescript@6.0.3`) only where the TS 7 API has no equivalent yet
  (synchronous callers under Bun, checker-heavy generators), and patch a
  dependency that needs the classic API to it (`@hey-api/openapi-ts`,
  Pulumi's ts-node in `infra/`); TypeDoc keeps the classic peer Bun installs
  beside it. The agent runtime keeps `typescript@5.9.3` because agents' code
  and the script checker get that classic module in the runtime image
  (changing it is a teammate major), and type-checks with the repository's
  TypeScript 7 by path. Bun links the alphabetically first `tsc` bin, so
  installing `@typescript/typescript6` would make every `tsc` script run
  TypeScript 6 through its `@typescript/old`.

## Data

### Query callback lifetimes

Query options can remain cached after their UI unmounts, including for
disabled queries: for `gcTime`, and indefinitely on a query other views still
observe, which keeps its last observer's options. Callbacks created inside
hooks can retain component accessors, Solid owners, and detached DOM through
shared closure environments, even when a callback only references a locally
resolved ID. This does not mean every closure captures every local variable.

- Resolve reactive inputs inside the `useQuery` / `useInfiniteQuery` options
  accessor so inputs still update reactively. Names ending in `Options` count
  as factories.
- The ast-grep rule `ts-/tsx-no-inline-query-callbacks` checks functions
  written in a query hook's options, and in `queryOptions` or client
  `fetchQuery`-family options inside a `use*`, `create*`, or component
  function or an object method. It does not see references to hook-local
  functions or wrapper-hook arguments, so check those by hand.
- Keep pure selectors and polling policies at module scope or inside the
  factories.
- For reactive selection, pass plain snapshots of the needed values (channel
  names, a resolved document ID). Naming a function or copying an ID inside
  the hook does not isolate its closure from the hook.
- Callers of wrapper hooks such as `useSoupItemsQuery` and
  `createGroupedSoupQueries` pass entity filters (`meta.itemFilter`,
  `meta.insertFilter`, a grouped view's `entityFilter`) from a component or
  view context; those are cached too.
- Hooks in `src/lib/urql-solid` are exempt because their observers are
  created per mount and destroyed on cleanup, so nothing outlives the
  component.

### Query call sites and refetches

- **FE-29** When reviewing a new query call site (`useQuery` /
  `useInfiniteQuery` or a hook from `src/lib/queries/**`), walk up the
  component tree and find the boundary that would catch its suspension. If
  none exists below the app root, or the nearest one is far outside the
  component's own UI scope (the route-level boundary in
  `apps/web/src/routes/Root.tsx`, whose fallback blanks unrelated UI), flag it
  and ask which boundary is intended.
- **FE-49** Solid Query returns new objects on every refetch, so without
  `reconcile: 'id'` rows under open lists and pickers remount and drop focus.
