---
description: "Use the web app's standard libraries and house helpers: ts-pattern, neverthrow, TanStack Query, solid-primitives, @macro-inc/machine, Kobalte wrappers, and friends."
paths:
  - "apps/web/**"
  - "packages/**"
globs: "apps/web/**,packages/**"
alwaysApply: false
---

# Web libraries

Reach for these before writing a helper or adding a dependency. `packages/sdk` throws
`MacroApiError`, and `services/` Bun and Worker code throws and validates with zod.
Details: [reference](../../../apps/web/docs/reactivity-and-data-reference.md#libraries).

- **FE-35** Branch with `match(x).with(...).exhaustive()`, never a `switch` on a
  discriminant (`event.key` is fine). `.otherwise` only for open domains; a wire
  payload with a closed type uses `.exhaustive((unknown) => fallback)`: reads fall back,
  writes fail. Parse strings first (`stringToItemType`, `parseEntityType`). ast-grep
  `ts-/tsx-exhaustive-boundary-fallback`, CI error.
- **FE-36** Fallible calls return neverthrow `Result`/`ResultAsync`; new errors are
  `{ kind }` unions, transport keeps `ResultError<Code>[]`. Early-return on `isErr()`,
  chain with `andThen`/`mapErr`, enter with `fromPromise`/`fromThrowable`/
  `catchToResult`. Never try/catch a `Result`; `_unsafeUnwrap` is test-only.
- **FE-37** `queryFn`/`mutationFn` cross with `throwOnErr` (`@core/util/result`), never a
  raw throw: `ThrownResultError` carries the codes retry and auth read.
- **FE-38** Server state is TanStack Query: module-scope `queryOptions` factories,
  `useQuery(() => xQueryOptions(id()))`, keys from `keys.ts` (`createQueryKeys`, never
  inline arrays), optimistic `onMutate` (cancel, snapshot, patch, return context).
  GraphQL reads use `src/lib/urql-solid` / `createLiveQuery`.
- **FE-39** Check `@solid-primitives/*` first and declare what you import. Debounce
  through `@core/util/debounce` (`debouncedDependent`), never `setTimeout` pairs; a
  phase's one-shot timer goes in a machine scope (FE-79).
- **FE-79** State machines use `@macro-inc/machine` (FE-80 says when): a pure
  `MachineDef` tested with `step`/`simulate`, run by `createSolidMachine`; a state's
  timers, listeners, and async work go in `scopes`, one-shot effects in commands
  (`packages/machine/README.md`).
- **FE-40** Use the `@ui/components/*` wrapper over `@kobalte/core`; merge classes with
  `cn` (`@ui/utils/classname`), never `twMerge` or `clsx`.
- **FE-41** HTTP goes through service clients (`safeFetch`, `fetchWithToken`,
  `fetchWithAuth`); raw `fetch` only for presigned or blob URLs.
- **FE-42** zod (v4) validates at boundaries only: route and search params, persisted
  state, service responses, worker request bodies.
- **FE-43** Ids: `uuid` `v7` for persisted entities (`v5` deterministic),
  `crypto.randomUUID()` for ephemeral or optimistic ids, `nanoid` for Lexical and canvas
  node keys; never `Math.random()`, `uuid` `v4`, or `short-uuid`.
- **FE-44** Dates: `date-fns`, `@date-fns/tz`, `@core/util/date` and `time`;
  `Intl.DateTimeFormat` to display. No dayjs, luxon, moment, or Temporal.
- **FE-45** Virtualize with `virtua`; persist UI state with `makePersistedState` and a
  zod schema, never raw `localStorage`.
- **FE-46** Reuse `deepEqual`, `structuredClone`, and `@tanstack/pacer`. `effect` stays
  in the modules the reference lists, apart from neverthrow. No lodash, immer, axios,
  ky, or validator.
- **FE-76** `typescript` is TypeScript 7 (`tsc`): use `typescript/async` (Bun),
  `typescript/sync` (Node), `typescript/ast`; `typescript6` only where TS 7 lacks the
  API. Never install `@typescript/typescript6`. The agent runtime (`packages/muppet`,
  `packages/teammate`) keeps `typescript@5.9.3`.
