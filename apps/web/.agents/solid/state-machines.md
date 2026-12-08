# State machines

Read when a lifecycle has phase timers, async work that a later event cancels, per-phase resources, or events that arrive mid-handling.

## When to use a machine

- **DO** use a `@macro-inc/machine` state machine when signals and effects would otherwise guard each other: phase timers, cancellable async work, resources that live for one phase, or overlapping events (FE-80).
- **DON'T** use one for a plain union with none of those, such as open/closed or the selected tab; that stays `createSignal<Union>()`.
- **DO** keep text the user types in its own signal: every accepted transition restarts the state's scope, even to the same tag.

## The definition is pure

- **DO** write the `MachineDef` as a pure module: no Solid, timers, or queries (FE-79).
- **DO** move the table into its own module once it grows.
- **DO** return a `Transition` (next state and optional commands) from each state's `on`, or `undefined` to ignore the event.
- **DO** return `undefined` to leave a running scope alone; an ignored event does not restart it.
- **DO** end each `match(e)` with `.exhaustive()`.

```ts
flashing: {
  on: (s, e) =>
    match(e)
      .with({ t: 'flash-elapsed' }, () => release(s))
      .with({ t: 'reset' }, () => RESET)
      .with({ t: 'root-scroll-done' }, { t: 'reply-scroll-done' }, () => undefined)
      // …
      .exhaustive(),
},
```

## The runner owns the world

- **DO** put a state's timers, listeners, and async work in `scopes`; a scope starts the work and returns the cleanup that cancels it or marks late results stale.
- **DO** emit one-shot effects as `commands`, run by `execute`.
- **DO** read `state()` or `matches(tag)` and send events with `dispatch`.
- **DO** run it with `createSolidMachine` from `@macro-inc/machine/solid`; its owner disposes it, and without an owner you call `dispose()`.
- **DO** use `createMachine` from `@macro-inc/machine` to run the same options without Solid.

```ts
createSolidMachine<State, Event, Command>({
  def: targetMessageDef, // …
  scopes: {
    flashing: (_s, dispatch) => {
      const timer = setTimeout(() => dispatch({ t: 'flash-elapsed' }), TARGETED_MESSAGE_FLASH_MS);
      return () => clearTimeout(timer);
    },
  },
  execute: (cmd, dispatch) => { /* match(cmd)… dispatch({ t: 'pagination-restored' }) */ },
});
```

## Scopes that need Solid

- **DO** wrap a scope in `solidScope` only when it needs Solid computations or context; each run gets a fresh root that leaving the state disposes.
- **DO** configure the machine under the owner whose context the scope needs, and clean up with `onCleanup` inside it.
- **DO** check a flag that the cleanup clears before dispatching a late result.

```ts
placing: solidScope((state, dispatch) => {
  let current = true;
  onCleanup(() => { current = false; });
  onElementConnect(state.viewport, () => {
    queueMicrotask(() => {
      if (current) dispatch({ t: 'read', start: readStart(state) });
    });
  });
}),
```

## Testing

- **DO** test the table with `step` and `simulate` from `@macro-inc/machine`, not through the runner.
- **DO** pass the events a command would have produced explicitly; `step` and `simulate` run no scopes or commands.

```ts
import { simulate, step } from '@macro-inc/machine';

it('releases the highlight and keeps the pagination anchor', () =>
  expect(step(targetMessageDef, flashing(ROOT, 'm1'), { t: 'flash-elapsed' }))
    .toEqual({ state: idle('m1') }));

it('ignores flash-elapsed while idle', () =>
  expect(step(targetMessageDef, idle(), { t: 'flash-elapsed' })).toBeUndefined());

it('restores pagination once, then releases', () => {
  const run = simulate(targetMessageDef, initialState({ messageId: 'm1' }), [
    rootDone(),
    RESTORED, // the event the restore command would have produced
    ELAPSED,
  ]);
  expect(run.commands).toEqual([RESTORE('m1')]);
  expect(run.steps.map((s) => (s.result === 'ignored' ? 'ignored' : s.result.state.t)))
    .toEqual(['flashing', 'flashing', 'idle']);
});
```
