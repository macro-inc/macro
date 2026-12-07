---
description: "State ownership, reactivity, state machines, and async error handling."
paths:
  - "apps/web/**"
  - "packages/**"
globs: "apps/web/**,packages/**"
alwaysApply: false
---

# Solid reactivity and async

Contracts and incidents:
[reference](../../../apps/web/docs/reactivity-and-data-reference.md#solid).

- **FE-08** No ad hoc global state modules: subtree state lives in a scoped Context.
- **FE-09** Derive, don't sync: never copy one signal into another in an effect.
- **FE-10** `createEffect` is for external or imperative systems (DOM, third-party
  libraries, navigation), with `on()` for explicit dependencies; never to derive state.
  Put follow-up work (clear, blur, scroll) in the setter, not an effect on the signal,
  and set a library's state where it changes, not in an effect that corrects it.
- **FE-11** Check `solid-primitives` before writing a reactive utility.
- **FE-70** Related state that changes together lives in one `createStore`.
- **FE-80** Model a lifecycle as a state machine (FE-79), not signals and effects that
  guard each other: phase timers, async work a later event cancels, per-phase resources,
  events arriving mid-handling; a plain union stays `createSignal<Union>()`. A state's
  scope starts its work and its cleanup cancels it or marks late results stale. Every
  transition restarts the scope, even to the same tag: keep typed text in its own
  signal, and return `undefined` from `on` to leave a running scope alone.
- **FE-81** A parked desktop tab's panes stay mounted and run at full rate: hold
  render work at render leaves (`holdWhileParked`, `createLiveInterval`,
  `usePaneLive` in `split-layout/pane-activity.ts`), never stores, queries, or
  session state; read marks, view records, and presence read `usePaneShown`.
- **FE-12** `async`/`await`, not `.then()` chains; fallible calls return `Result`
  (FE-36), not `try`/`catch` (oxlint `promise/prefer-await-to-then`).
- **FE-13** Name multi-step async helpers; never float a promise: `await` or return it,
  or `fireAndForget(promise, surface)`. `void` never handles one (type-aware oxlint
  `typescript/no-floating-promises`, ast-grep `ts-no-expression-void`).
- **FE-14** Keep `Result`/`ResultAsync` intact end to end with the existing helpers
  (`throwOnErr` in `queryFn`, `catchToResult`); no ad hoc Promise/Result conversions.
- **FE-15** Guard once, at the top: an early return for missing or invalid state.
- **FE-52** Read flags, `isEditable()`, and the current user in a reactive scope, never
  a mount snapshot; a loading flag is not "off".
- **FE-58** A memo building an array or object reads each input through its own memo so
  the result keeps its identity, and setters write nothing when nothing changed, or a
  control's `onChange` loops until the stack overflows.
- **FE-59** Browser callbacks and code after an `await` have no owner: wait for an
  element with `onElementConnect` (ast-grep `ts-/tsx-no-ownerless-element-connect`) and
  register setup-time cleanup at setup. Never call a query or mutation hook there or in
  a handler; run such a mutation with `getMutationCache().build(...).execute(...)`.
- **FE-75** A walk over a whole large query result reads `unwrap(query.data)`
  (`solid-js/store`); for a `reconcile` query, `querySnapshot(query.data)`.
- **FE-77** Never read a memo, or a prop or accessor it may back, in a cleanup or what
  it calls synchronously: a stale memo re-runs its owner mid-disposal, even untracked.

## Solid patterns

- Use `Switch`/`Match` for exclusive states and `children(() => props.children)` for reused children.
- Omit props instead of overriding a spread with `undefined`.
- Forward optional prop refs through callbacks; direct JSX bindings can assign into getter-only props.
- Call hooks in the component body and pass the result, never in a JSX prop
  (`source={useX()}` reruns the hook on every read).
- Gate `query.data` in a body or eager `createMemo` on `isSuccess` or `queryReadyGate`:
  a pending query, even disabled, suspends the nearest `<Suspense>`.
- `createMemo` only for identity or expensive work. No `Set` or `Map` in a signal.
