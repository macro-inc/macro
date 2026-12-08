# Effects and setters

Read before adding a `createEffect`, or when follow-up work (clear, blur, scroll, reset) must happen after a value changes.

## Follow-up work goes in the setter

- **DO** put follow-up work in the setter, or in a named action the call site calls, so reading the call site shows everything that happens (FE-10).
- **DON'T** add `createEffect(on(signal, …))` to react to your own state change.
- **DO** set a third-party library's state at the place where it changes.
- **DON'T** add an effect that notices the library is out of date and corrects it.

```ts
const togglePin = (target: CallPin<RemoteParticipant>) => {
  options.pin.togglePin(target);
  setHideParticipants(false); // ✅ not createEffect(on(activePin, …))
};
```

## Effects drive external systems

- **DO** use `createEffect` only to push state into something Solid does not own: the DOM, a third-party library such as Lexical, or navigation (FE-10).
- **DO** name dependencies explicitly with `on(source, fn)`, so a read inside `fn` does not add a dependency.
- **DO** pass `{ defer: true }` when the effect must not run on the initial value.
- **DON'T** use an effect to derive state or to copy one signal into another (FE-09); write a function or a memo instead.

```ts
createEffect(on(known, draw, { defer: true })); // redraws the Lexical field when `known` changes
```

## Before writing a reactive helper

- **DO** check `@solid-primitives/*` first and declare the package you import from in `package.json` (FE-11).
- **DO** debounce a reactive input with `debouncedDependent` from `@core/util/debounce`, not a pair of `setTimeout`s in an effect.

```ts
const query = debouncedDependent(() => search().trim(), SEARCH_DEBOUNCE_MS);
const settling = () => search().trim() !== query();
```

Not for timers that belong to one phase of a lifecycle: read [state machines](state-machines.md).
