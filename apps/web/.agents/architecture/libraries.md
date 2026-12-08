# Libraries

Read before writing a helper or adding a dependency in `apps/web` or `packages/` (except `packages/sdk`): branching, debouncing, classes, HTTP, validation, IDs, dates, lists, persistence, and TypeScript tooling.

Reach for the library or house helper listed here first.
Fallible calls and `Result` are in [results and errors](results-and-errors.md); server state and query factories (FE-38) are in [queries](../data/queries.md).

## Branching with ts-pattern (FE-35)

- **DO** branch on a discriminant with `match(x).with(…).exhaustive()`, never a `switch` (a `switch` on `event.key` is fine).
- **DO** use `.otherwise` only for open domains: arbitrary strings, error codes.
- **DO** keep the compile-time check on a closed type whose sender ships separately (a Tauri plugin, a worker, the network) with `.exhaustive((unknown) => fallback)`.
- **DO** use bare `.exhaustive()` only for values the client builds itself.
- **DO** fall back on read paths; on write paths and request handlers fail instead (`err`, a rejected mutation, an `ok: false` reply), never send a default.
- **DO** parse strings into a union first (`stringToItemType`, `parseEntityType`) instead of matching raw strings.

```ts
return match(role) // TeamRole: generated service enum
  .with(TeamRole.owner, () => 'owner' as const)
  .with(TeamRole.admin, () => 'admin' as const)
  .with(TeamRole.member, () => 'member' as const)
  .exhaustive(() => undefined); // ✅ a read path falls back on an unknown role
```

## Reactive utilities and debouncing (FE-39)

- **DO** check `@solid-primitives/*` before writing a reactive utility, and add the package you import to `package.json`.
- **DO** debounce a reactive input with `debouncedDependent` from `@core/util/debounce`.
- **DON'T** debounce with a pair of `setTimeout` calls.
- **DO** put a timer that belongs to one phase of a lifecycle in a `@macro-inc/machine` scope (FE-79).

```ts
const query = debouncedDependent(() => search().trim(), COMPANY_PICKER_SEARCH_DEBOUNCE_MS);
const settling = () => search().trim() !== query();
```

## Components and classes (FE-40)

- **DO** use the `@ui/components/*` wrapper instead of importing `@kobalte/core` directly.
- **DO** merge classes with `cn(…)` from `@ui/utils/classname`.
- **DON'T** use `twMerge` or `clsx`.

## HTTP (FE-41)

- **DO** send requests through service clients built on `safeFetch` (`@core/util/safeFetch`), `fetchWithToken` (`@core/util/fetchWithToken`), or `fetchWithAuth` (`@service-auth/fetch`).
- **DON'T** call raw `fetch`, except for presigned or blob URLs.
- **DON'T** add axios or ky.

## Validation (FE-42)

- **DO** validate with zod (v4) at boundaries only: route and search params, persisted state, service responses, worker request bodies.
- **DON'T** validate values the app built itself.

## IDs (FE-43)

| Need | Use |
| --- | --- |
| Persisted entity | `v7` from `uuid` (`v5` when it must be deterministic) |
| Ephemeral or optimistic ID | `crypto.randomUUID()` |
| Lexical or canvas node key | `nanoid` |

- **DON'T** use `Math.random()`, `uuid` `v4`, or `short-uuid` for IDs.

## Dates (FE-44)

- **DO** compute with `date-fns`, `@date-fns/tz`, and the helpers in `@core/util/date` and `@core/util/time`.
- **DO** display with `Intl.DateTimeFormat`.
- **DON'T** add dayjs, luxon, moment, or Temporal.

## Lists and persisted UI state (FE-45)

- **DO** virtualize new lists with `virtua` (`virtua/solid`); `@tanstack/solid-virtual` remains only in some existing lists.
- **DO** persist UI state with `makePersistedState` from `@app/lib/persistence`, with a zod schema for what it restores.
- **DON'T** read or write `localStorage` directly for UI state.

## Utilities (FE-46)

- **DO** compare with `deepEqual` from `@core/util/compareUtils` and copy with `structuredClone`.
- **DO** coalesce requests with `AsyncBatcher` or `Queuer` from `@tanstack/pacer`.
- **DON'T** add lodash, immer, or validator.
- **DON'T** use `effect` outside the modules that already use it (the GraphQL cache worker and the Soup and contacts backfill and sync streams), and never beside neverthrow in one module.

## State machines (FE-79)

- **DO** model a lifecycle with `@macro-inc/machine`: a pure `MachineDef` tested with `step`/`simulate`, run by `createSolidMachine`, with timers and async work in `scopes` and one-shot effects as commands.

Not for when or how to write one: read [state machines](../solid/state-machines.md).

## TypeScript tooling (FE-76 (libraries))

- **DO** treat `typescript` as TypeScript 7 (`tsc`); its root export has no compiler API.
- **DO** import `typescript/async` under Bun (the sync API can't use Bun's pipes), `typescript/sync` under Node, and `typescript/ast` for the AST.
- **DO** import `typescript6` (`npm:typescript@6.0.3`) only where TypeScript 7 lacks the API: synchronous callers under Bun, checker-heavy generators, and dependencies patched to the classic API (`@hey-api/openapi-ts`, Pulumi's ts-node in `infra/`).
- **DON'T** install `@typescript/typescript6`: Bun links the alphabetically first `tsc` bin, so every `tsc` script would run TypeScript 6.
- **DON'T** change the agent runtime's `typescript@5.9.3` (`packages/muppet`, `packages/teammate`) as a routine upgrade; it ships in its image, and changing it is a major release of the teammate runtime.
