---
description: "State ownership, reactivity, state machines, and async error handling."
paths:
  - "apps/web/**"
  - "packages/**"
globs: "apps/web/**,packages/**"
alwaysApply: false
---

# Solid reactivity and async

State ownership, reactivity, state machines, and async error handling.

- **FE-08** No ad-hoc global state modules — shared state for a subtree lives in
  a Context scoped to a clear ownership boundary.
- **FE-09** Derive, don't sync — an effect that only copies one signal into
  another similarly-shaped signal should be a derived signal at the appropriate
  level.
- **FE-10** `createEffect` is for external/imperative systems only (DOM APIs,
  third-party libs, navigation events) — never for deriving state; use `on()` to
  make dependencies explicit when an effect is warranted. Prefer wrapping the
  setter over `createEffect(() => { if (signal()) sideEffect() })` when setting
  a value should also clear related UI, blur a control, or scroll. Set a
  library's state where it changes (a prop or an event handler), not
  in an effect that watches the library and corrects it afterwards.
- **FE-11** Check `solid-primitives` before writing a custom reactive utility.
- **FE-70** Keep related state that changes together in one createStore, not parallel signals.
- **FE-80** Model a lifecycle as a state machine (FE-79), not as signals and
  effects that guard each other: phases with timers, async work a later event
  cancels or supersedes, resources held for one phase, or events that arrive
  while an earlier one is still being handled. A state's scope starts that
  work, and its cleanup, run when the state is left, cancels it or marks late
  results stale so they dispatch nothing. A standalone union with none of
  these (open or closed, the selected tab) stays a plain
  `createSignal<Union>()`. Every accepted transition cleans up the current
  scope and starts the next, even to the same tag: keep fast-changing values
  such as typed text out of a state that owns a scope (give them their own
  signal), and return `undefined` from `on` for an event that must leave a
  running scope alone.
- **FE-12** `async`/`await`, not `.then()`/`.catch()` chains; fallible calls
  return `Result` (FE-36) rather than being wrapped in `try`/`catch`. Enforced
  by oxlint `promise/prefer-await-to-then` — `bun run lint:oxlint` from the
  repository root.
- **FE-13** Extract multi-step async coordination into named helper functions,
  and never leave a promise floating: `await` or `return` it, or start a
  deliberate fire-and-forget with `fireAndForget(promise, surface)` from
  `@core/util/fireAndForget`, which reports a rejection through
  `Telemetry.error`, except a page navigating away from its cache work
  (`isCacheNavigationCancellation`, which other cache error reporters share). When a failure needs recovery (reset state, show the
  feature's existing toast), catch it where the work starts instead. `void`
  never marks a promise as handled, because whether a promise can reject isn't
  visible in its type. Call the TanStack `QueryClient` methods that can't reject
  without `throwOnError` (`cancelQueries`, `invalidateQueries`,
  `refetchQueries`, `resetQueries`, `prefetchQuery`, `prefetchInfiniteQuery`)
  bare. Enforced as errors by type-aware oxlint
  `typescript/no-floating-promises` with `ignoreVoid: false` (`bun run
  lint:oxlint` from the repository root, `just check`, and CI) and by the
  ast-grep rule `ts-no-expression-void`, which bans `void` outside a statement
  (`() => void p()`), where the lint can't see the promise.
- **FE-14** Keep neverthrow `Result`/`ResultAsync` intact end-to-end — use the
  existing helpers (`ResultAsync`, `throwOnErr` in `queryFn`, `catchToResult`)
  instead of ad hoc `Promise <-> Result` conversions.
- **FE-15** Guard once, at the top — missing/invalid state gets an early return
  at the start of the function or hook, not a repeated check in every branch or
  a silent fall-through.

## Solid patterns

- Use `Switch`/`Match` for mutually exclusive render states instead of nested `Show` fallbacks.
- Resolve JSX children with `children(() => props.children)` before reusing or inspecting them; repeated prop reads can recreate components.
- Omit props explicitly instead of overriding a spread prop with `undefined`; Solid's `mergeProps` falls back to the spread value.
- Forward optional prop refs through callbacks (`ref={(el) => props.sectionRef?.(el)}`); direct bindings can assign into getter-only props.
- Call a hook (a query, a mutation, `use*`) in the component body and pass its result, never inside a component's JSX prop (`source={useX()}`): Solid compiles that prop into a getter, so every read of `props.source` runs the hook again and starts a new query, and a context hook read from a handler or after an `await` throws, having no owner (`id={useBlockId()}` broke deleting a project on touch).

- Avoid createEffect. Legitimate uses: syncing with external/imperative systems
  (DOM APIs, third-party libs). If you're using it to derive state or trigger
  updates, use a derived signal or wrap the setter instead.
- Prefer wrapping the setter over `createEffect(() => { if (signal())
  sideEffect() })`. When setting focus/selection should also clear another stop,
  blur a control, or scroll, put that work in the setter (or a named helper the
  setter calls) so the action is explicit at the call site — not a distant
  effect watching the signal.
- Use createMemo only when you need referential stability or the derivation is
  expensive. Cheap derivations (() => a() + b()) don't need it regardless of
  subscriber count.
- Before rolling your own reactive utility, check solid-primitives first.
- Never store `Set` or `Map` in signals; use arrays for small selections and reactive collections for keyed data.
- Never read a solid-query `query.data` unguarded from a component body or an
  eager `createMemo`. `data` is a resource read: while the query is pending it
  suspends the caller's nearest `<Suspense>`, which detaches and re-attaches
  that whole subtree — a blank flash, lost scroll position, remounted editors.
  Gate the read on status (`query.isSuccess ? query.data : fallback`, or
  `queryReadyGate` from `src/lib/queries/gate.ts`); an `isLoading` check is not
  enough, because a disabled or paused query is pending without loading and its
  data read still suspends. Every other field is a plain store read and is safe.
  Remember `createMemo` runs immediately, so a guard inside a `<Show>`/`<Match>`
  further down does not save you. This has blanked the calendar grid twice — see
  `focusTarget` in `src/features/block-calendar/CalendarBlockAdapter.tsx` and
  `useSystemSkillsQuery`.
- **FE-75** A computation that walks a whole large query result (thousands of
  rows, or rows with nested arrays) reads `unwrap(query.data)` from
  `solid-js/store`, not `query.data`. The result is a store proxy, so every
  field read in a tracked scope creates a signal: walking a 14,700-channel
  list tracked held about seven times the list's own memory. The read of
  `query.data` still tracks the result being replaced, which is every update
  of a query without `reconcile`. A query with `reconcile` updates rows in
  place without replacing `data`, so an unwrapped walk would miss them: keep
  its reads tracked, or read `querySnapshot(query.data)` from
  `@graphql-cache/exchange/live-query`. For a normalized-cache result that is
  an immutable snapshot, which keeps each unchanged row's object across
  results, so a reader compares rows by identity; for any other result it is
  the value itself (Soup copies an uncached result with `serverSnapshot`).
  Soup mappers take only plain records (`plainSoupRecord`).
- **FE-52** Read reactive values (feature flags, `isEditable()`, the current
  user) inside a reactive scope, never as a snapshot at mount. A flag that is
  still loading is not "off".
- **FE-58** A memo that builds an array or object must not recompute on
  unrelated changes: read each input through its own memo first, so the result
  keeps its identity while its contents do. A prop that looks like a plain
  string often reaches you from an accessor that rereads the whole editor
  state, and a fresh `options` array makes a Kobalte `Select` re-assert its
  selection and call `onChange` again. Pair it with setters that write nothing
  when nothing changed (`setReminderMinutes` and `setField` in
  `create-calendar-event-form-controller.ts`): without both, the control's
  answer edits the state that produced it and the loop only ends in a stack
  overflow that takes the app down.
- **FE-59** Browser callbacks (observers, timers, listeners) run without a
  Solid owner: `onCleanup` there never runs, and computations created there,
  including the memo behind a `cond && value` prop read, are never disposed.
  Wait for an element to enter the document with `onElementConnect` from
  `@core/util/onElementConnect`, which runs the callback under the caller's
  owner, and register cleanup for setup-time resources (plugins, debounced
  saves) at setup, not in that callback. Enforced by ast-grep
  `ts-/tsx-no-ownerless-element-connect`, CI error. Code after an `await`
  has no owner either: never call a query or mutation hook (`useMutation`,
  a `use*Query` or `use*Mutation`) there or in a handler. Its computations
  and cache subscription are never disposed: the computations can join the
  reactive graph of views that are mounted, keeping them alive after they
  close, and its observer keeps the mutation in the cache for the session.
  Run such a mutation from module-scope options with
  `queryClient.getMutationCache().build(...).execute(...)`, which leaves no
  observer behind, as `recordHistoryView` in `queries/history` does.
- **FE-77** Never read a memo, or a prop or accessor that may be backed by
  one, in a cleanup or in anything it calls synchronously: if the update
  disposing the owner left the memo out of date, reading it re-runs that
  owner in the middle of its disposal, which runs the same cleanups again,
  even under `untrack`. Lexical calls a root listener once more as it
  unregisters it, so stop such a listener before unregistering it
  (`searchOperatorHighlights`).
