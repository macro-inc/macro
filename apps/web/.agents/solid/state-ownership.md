# State ownership

Read when deciding where a piece of state lives, how user edits sit on top of loaded data, or how a value resets when its source changes.

## Pick the smallest owner

Pick the first owner that fits.

1. **A local signal in the component** for one component's UI state, such as `menuOpen` or `drawerOpen` (FE-71).
2. **A primitive** (a `create…` function in `primitives/`) when the logic is real or more than one component shares it (FE-71).
3. **A scoped Context** provided at the root of the subtree that shares the state (FE-08).

- **DON'T** move a single component's open/closed flag into a primitive or a context.
- **DON'T** create a module-level store or signal that any component can import (FE-08).
- **DO** make a context's hook throw when its provider is missing, so a missing provider fails at mount instead of reading `undefined`.

```ts
export function useMarkdownDocument(): MarkdownDocumentContextValue {
  const context = useContext(MarkdownDocumentContext);
  if (!context) {
    throw new Error('MarkdownDocumentProvider is required');
  }
  return context;
}
```

## Edits are an overlay on the source

- **DO** keep a user's unsaved edits as an overlay on the loaded value and read both through one accessor (FE-09).
- **DON'T** copy the loaded value into a signal with an effect and edit the copy; the copy goes stale when the source updates.

```ts
const [edits, setEdits] = createSignal<string | undefined>();
const title = () => edits() ?? query.data?.title ?? ''; // ✅ one accessor, source wins until edited
```

## Fields written together share one store

- **DO** keep related fields that change together in one `createStore` and write them in one call (FE-70 (solid)).
- **DON'T** split them across signals that an effect keeps consistent.

## Reset by recording, not by effect

- **DO** derive "reset when X changes" by storing X next to the value when it is written, then comparing on read.
- **DON'T** add an effect that clears the value when X changes.

```ts
const [state, setState] = createStore<CallStageState>({
  hidden: false,
  hiddenShareRevision: 0,
});
// ✅ hidden lapses by itself when a new share starts; no effect resets it
const hideParticipants = () =>
  state.hidden && state.hiddenShareRevision === shareRevision();
const setHideParticipants = (hidden: boolean) =>
  setState({ hidden, hiddenShareRevision: shareRevision() });
```

Not for lifecycles with timers or cancellable work: read [state machines](state-machines.md).
