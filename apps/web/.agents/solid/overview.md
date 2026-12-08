# Solid

Read before writing or changing reactive code in the web app: signals, stores, memos, effects, async handlers, or components that read queries or flags.

## Core rules

- **DO** derive values instead of syncing them: never copy one signal into another inside an effect (FE-09).
- **DO** put follow-up work in the setter or a named action, not in an effect that watches the signal (FE-10).
- **DO** keep state in the smallest owner that works: a component signal, then a primitive, then a scoped Context (FE-71, FE-08).
- **DO** check `@solid-primitives/*` before writing a reactive utility, and declare the package you import from (FE-11).
- **DO** model a lifecycle with timers, cancellable work, or events that arrive mid-handling as a state machine (FE-80).
- **DON'T** add a global state module; state shared by a subtree lives in a Context provided at its root (FE-08).
- **DON'T** use `.then()` chains or `try`/`catch` for fallible calls; `await` a `Result` and branch on it (FE-12).

## Derivations and collections

- **DO** write cheap derivations as plain functions: `const total = () => a() + b();`, whatever the subscriber count.
- **DO** use `createMemo` only for a stable identity or for expensive work.
- **DO** keep a small selection as an array in a signal.
- **DO** keep keyed reactive data in a `ReactiveMap` from `@solid-primitives/map`.
- **DON'T** put a `Set` or `Map` inside a signal; mutating it notifies nothing, and replacing it notifies everything.

```ts
import { ReactiveMap } from '@solid-primitives/map';

const rows = new ReactiveMap<string, RowRead>();
rows.set(id, read); // ✅ only readers of `id` rerun
```

## Reading queries and flags in components

- **DO** gate a `query.data` read in a component body or a `createMemo` on `query.isSuccess` or `queryReadyGate(query)`.
- **DON'T** rely on a `<Show>` or `<Match>` further down to guard it: `createMemo` runs eagerly, and a pending query (even a disabled one) suspends the nearest `<Suspense>`.
- **DO** read feature flags, `isEditable()`, and the current user inside the accessor that uses them (FE-52).
- **DON'T** snapshot them into a `const` at mount: a flag that is still loading is not "off", and the snapshot never updates.

```tsx
const focus = useFeatureFlag(enableEmailFocus);
// ❌ false while the flag loads, and never updates
const enabled = focus().enabled;
// ✅ rereads when the flag resolves; `loading` tells "not answered yet" from "off"
const showFocus = () => !focus().loading && focus().enabled;
```

Not for query option factories, keys, or call sites: read [queries](../data/queries.md).
