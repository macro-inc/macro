# Solid

Reactivity, state ownership, effects, async, and state machines in the web app.
Details for [`solid.md`](../../../.agents/rules/web/solid.md) and FE-79 in
[`libraries.md`](../../../.agents/rules/web/libraries.md). Query rules live in
[data](data.md); component composition in [ui components](ui-components.md).

## State ownership

- Pick the smallest owner: a local signal in the component (FE-71), a primitive
  when the logic is real or shared, a scoped Context for a subtree (FE-08). A
  context's hook throws when its provider is missing (see `useMarkdownDocument`).
- Keep user edits as an overlay on the source, read through one accessor (FE-09).
- Derive "reset when X changes" by recording X with the value, not with an effect
  that clears it. Fields written together share one store (FE-70 (solid)).

From `src/features/channel/Call/primitives/create-call-stage.ts`:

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

- Cheap derivations (`() => a() + b()`) are plain functions, whatever the
  subscriber count; `createMemo` is for identity or expensive work.
- Small selections are arrays; keyed reactive data is `ReactiveMap`
  (`@solid-primitives/map`), never a `Set` or `Map` inside a signal.

## Effects and setters

- FE-10: follow-up work goes in the setter or a named action it calls, so the call
  site shows it.

From `create-call-stage.ts`:

```ts
const togglePin = (target: CallPin<RemoteParticipant>) => {
  options.pin.togglePin(target);
  setHideParticipants(false); // ✅ not createEffect(on(activePin, …))
};
```

- An effect drives an external system, with explicit dependencies. From
  `src/features/next-soup/soup-view/filters-bar/search-operator-highlight.ts`:

```ts
createEffect(on(known, draw, { defer: true })); // redraws the Lexical field
```

## Control flow in JSX

- Two or more exclusive branches use `<Switch>`/`<Match>` (rule: Solid patterns);
  one optional element uses `<Show>`. No nested `<Show fallback>` chains and no
  ts-pattern `match()` inside JSX.
- The default arm is `<Match when={true}>`. To narrow a union, pass the narrowed
  value (or `undefined`) to `when` and take it in a keyed callback child.

From `src/features/projects/views/projects-list.tsx`:

```tsx
<Switch>
  <Match when={collection.state().kind === 'loading'}>{props.loadingContent}</Match>
  {/* … */}
  <Match when={true}>
    <ListViewport items={collection.items()} /* … */>
      {(row) => (
        <Switch>
          <Match when={row.kind === 'entity' ? row : undefined}>
            {(item) => <ProjectRow rowId={item().id} row={item().entity} /* … */ />}
          </Match>
```

## Children, props, and hooks

- Read `props.children` once through `children(() => props.children)` when you
  use it more than once; each raw read can recreate the components
  (`NotificationRowMenu` in `src/features/notifications-inbox/views/notification-row-menu.tsx`).
- Omit a prop instead of passing `undefined` over a spread: `mergeProps` falls
  back to the spread value.
- Forward an optional ref through a callback; binding `ref={props.ref}` can assign
  into a getter-only prop. From `src/features/channel/Thread/ThreadRow.tsx`:

```tsx
<div ref={(element) => props.ref?.(element)} data-channel-thread-row>
```

- Call hooks in the component body. Solid compiles a JSX prop into a getter, so
  `source={useX()}` runs the hook on every read, and a context hook read later from
  a handler has no owner.

```tsx
// ❌ src/features/settings/NativeApp.tsx: every props.updates read calls useTauri()
return <NativeAppPage updates={useTauri()} />;
// ✅ src/components/app/BundleUpdateProgressBar.tsx
const tauri = useTauri();
const progress = createMemo(() => { const s = tauri?.bundleUpdateStatus(); /* … */ });
```

## Reading queries in components

- A pending query's `data` suspends the nearest `<Suspense>`: the subtree detaches
  (blank flash, lost scroll, remounted editors). `isLoading` is not enough: a
  disabled or paused query is pending without loading. Other query fields are
  plain store reads.
- `createMemo` runs eagerly, so a `<Show>`/`<Match>` further down does not guard
  it. Gate with `queryReadyGate` (`src/lib/queries/gate.ts`), which also narrows
  `data`. From `src/features/email-view/components/EmailEmptyState.tsx`:

```ts
const blocked = () =>
  queryReadyGate(links) ? blockedInbox(links.data.links, inView) : undefined;
```

- FE-52: a flag that is still loading is not "off"; read it in the accessor that
  uses it, not into a `const` at mount.

## Memo identity (FE-58 (solid))

- A prop that looks like a string can come from an accessor that rereads a whole
  editor state, and a fresh `options` array makes a Kobalte `Select` re-assert its
  selection and call `onChange`. If that write rebuilds its own input, the loop
  ends in a stack overflow.
- Setters compare before writing. From
  `src/features/calendar/components/composer/create-calendar-event-form-controller.ts`:

```ts
const setReminderMinutes = (minutes: number[]) => {
  const normalized = normalizedReminderMinutes(minutes);
  if (arraysEqual(normalized, normalizedReminderMinutes(reminderMinutes()))) {
    return; // ✅ an answer that changes nothing writes nothing
  }
  setReminderEdits(normalized);
  notifyChange();
};
// setField ends the same way:
if (sameEditorFields(current, value)) return;
replaceState(value);
```

## Large result walks (FE-75 (solid))

- Large means thousands of rows, or rows with nested arrays. A query result is a
  store proxy: each field read in a tracked scope creates a signal, which can cost
  several times the list's own memory.
- `unwrap(query.data)` still tracks `data` itself, which is replaced on every
  update of a query without `reconcile`. A `reconcile` query patches rows in place,
  so an unwrapped walk misses updates: read `querySnapshot(query.data)`
  (`@graphql-cache/exchange/live-query`) or keep reads tracked. A normalized-cache
  snapshot keeps unchanged rows' objects, so compare rows by identity.
- Soup mappers take plain records (`plainSoupRecord`).

From `src/features/next-soup/soup-view/search-operator-lookup.ts`:

```ts
const joinedByName = createMemo(() => {
  if (!queryReadyGate(joinedQuery)) return undefined;
  const byName = new Map<string, string[]>();
  for (const { id, name } of unwrap(joinedQuery.data)) { /* … */ }
  return byName;
});
```

## Async and owners

- FE-12/FE-15: guard at the top, `await` the work, branch on `isErr()`. FE-13:
  name the helper; a result nobody needs goes to `fireAndForget`
  (`@core/util/fireAndForget`), which reports to `Telemetry.error` and skips
  `isCacheNavigationCancellation`. From
  `src/features/email-thread/primitives/discard-reply-draft.ts`:

```ts
const draftId = draft.db_id;
if (!draftId) return false;
// …
if (deleted.isErr()) {
  deps.notices.feedback.failure(t('emailThread.deleteDraftFailed'));
  fireAndForget(deps.refresh(), 'email-thread.discard-reply-draft');
  return false;
}
```

- A failure that needs recovery (reset state, the feature's toast) is handled where
  the work starts, not in `fireAndForget`.
- Call `cancelQueries`, `invalidateQueries`, `refetchQueries`, `resetQueries`,
  `prefetchQuery`, and `prefetchInfiniteQuery` bare: without `throwOnError` they
  cannot reject.
- FE-59: observers, timers, and listeners run with no owner, so `onCleanup` there
  never runs and their computations (even a `cond && value` prop read) leak.
  `onElementConnect` (`@core/util/onElementConnect`) calls back under the
  caller's owner. From `src/features/task-composer/views/mobile/task-composer.tsx`:

```ts
onElementConnect(header, () => {
  const observer = new IntersectionObserver(/* … */);
  observer.observe(header);
  onCleanup(() => observer.disconnect()); // ✅ runs: owner is the component
});
```

- Register cleanup for setup-time resources (plugins, debounced saves) at setup,
  not inside that callback.
- A mutation needed after an `await` or in a handler is built from module-scope
  options with no observer, as `recordHistoryView` in
  `src/lib/queries/history/history.ts` does:

```ts
const mutation = queryClient
  .getMutationCache()
  .build(queryClient, upsertToHistoryMutationOptions());
void (await catchToResult(async () => await mutation.execute(params)));
```

## Disposal (FE-77 (solid))

- A stale memo read during disposal re-runs its owner mid-teardown, running the
  same cleanups twice, even under `untrack`. Lexical calls a root listener once
  more as it unregisters, so stop the listener first. From
  `search-operator-highlight.ts`:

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

## State machines

- FE-80 decides when; a plain union with no timers, cancellable work, per-phase
  resources, or overlapping events (open/closed, selected tab) stays a signal.
- FE-79: the `MachineDef` is a pure module (no Solid, timers, or queries; split
  the table out once it grows). Each state's `on` returns a `Transition` or
  `undefined` (ignore; a running scope keeps going). Model on
  `src/features/channel/Channel/target-message.ts`:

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

- The runner owns the world: timers and listeners in `scopes` (return the
  cleanup), one-shot effects as `commands` run by `execute`. Read `state()` or
  `matches(tag)`, send with `dispatch`. `createSolidMachine`
  (`@macro-inc/machine/solid`) is disposed by its owner; without one, call
  `dispose()`. From `create-target-message-controller.ts`:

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

- Wrap a scope in `solidScope` only when it needs Solid computations or context;
  configure it under the owner whose context it needs and clean up with
  `onCleanup`. A late result checks a flag the cleanup clears. From
  `src/features/channels-view/components/rail/next/section-rows-scroll.ts`:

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

- Test the table with `step`/`simulate` (`@macro-inc/machine`), not the runner:
  `src/features/channel/Channel/tests/target-message.test.ts`. `createMachine` runs
  the same options without Solid. API: `packages/machine/README.md`.
