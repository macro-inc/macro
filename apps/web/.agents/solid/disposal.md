# Disposal and cleanup

Read when writing an `onCleanup`, a teardown function returned to a library, or a listener that may fire while its owner is being disposed.

A stale memo read during disposal reruns its owner in the middle of teardown, so the same cleanups run twice (FE-77 (solid)).
`untrack` does not prevent this.

## What a cleanup may read

- **DON'T** read a memo, or a prop or accessor that a memo may back, in a cleanup or in anything the cleanup calls synchronously.
- **DO** capture the values a cleanup needs at setup, in plain variables.
- **DON'T** wrap the read in `untrack` to make it safe; the rerun happens anyway.

## Stop listeners before they read

Some libraries call a listener once more while unregistering it; Lexical calls a root listener as it is removed.

- **DO** set a torn-down flag first, so that final call reads nothing.
- **DO** unregister listeners before disposing the reactive state they read.

```ts
let tornDown = false;
const draw = () => {
  if (tornDown) return; // ✅ the final root-listener call reads nothing
  // … reads bindings(), scope(), known()
};
return () => {
  tornDown = true;
  unregisterUpdate();
  unregisterRoot();
  stopKnown();
};
```

## Writes during teardown

- **DON'T** write a signal that the view's memos read during the teardown that unmounts its writer; the write makes those memos stale while their owner is being cleaned.
- **DO** defer such a release to a microtask, and only clear it if nothing replaced it.

```ts
const registerSearchField = (field: EmailSearchField) => {
  setSearchField(field);
  onCleanup(() =>
    queueMicrotask(() =>
      setSearchField((current) => (current === field ? undefined : current))
    )
  );
};
```

## Where cleanup is registered

- **DO** register cleanup for a resource made at setup (a plugin, a debounced save) at setup, under the component's owner.
- **DON'T** call `onCleanup` inside an observer, timer, or listener callback or after an `await`: there is no owner, so it never runs (FE-59).
- **DO** give a late async result a flag that the cleanup clears, so a result arriving after disposal does nothing.

Not for cleanup of a machine state's work: read [state machines](state-machines.md).
