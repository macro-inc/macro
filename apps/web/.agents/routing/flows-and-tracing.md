# Flows and tracing

Read when a view loads data, mounts a lazily loaded region, or has an in-view action whose time a user waits on.

A view's load and its in-view interactions are traced with `@app/observability/flow`; each routed view must show up as one connected trace with its phases.

## View loads

- Every routed view is already a `view.<route id>` `<TraceFlow>`; add phases to it, never a second root span.
- **DO** call `usePending(name, accessor)` right after each initial query, reading status only (`isLoading`, a state tag).
- **DON'T** read `query.data` in a `usePending` accessor; it would suspend.
- **DO** wrap an independently loaded subtree in `<TraceFlow name>` inside its `<Suspense>`.
- **DO** pass `key` to restart that flow when the subtree shows a new entity in place.
- **DO** call `useFlow()` while the component is created, and run imperative loads through its `task(name, async (span) => …)` later, for example in a handler.
- **DO** wrap content nobody waits for in `<OutsideFlow>`, so it doesn't hold the view's trace open.

```tsx
const state = createMyActivityState(context, () => props.scope);
usePending('activity.feed', () => state.feed().t === 'loading');
usePending('activity.overview', () => props.scope !== 'team' && state.overview().t === 'loading');
```

```tsx
<Suspense fallback={<EmailListFallback />}>
  <TraceFlow name="email.list" key={() => `${state.tab}:${savedViewKey() ?? ''}`}>
    <EmailList ref={setListElement} pane={listPane()} />
  </TraceFlow>
</Suspense>
```

```ts
const flow = useFlow();
const open = () =>
  flow.task('pptx.open', async (span) => {
    span.setAttr('document.id', props.documentId);
    span.setAttr('pptx.bytes', props.stored.bytes.byteLength);
    // …
  });
```

## In-view interactions

- **DO** start `beginInteraction('feature.action')` for an in-view action that mounts content (switching a tab, opening a detail), and call `.end()` in a `finally`.
- **DON'T** hand-roll a root span for an interaction.

```ts
const interaction = beginInteraction('email.tab', {
  attributes: { 'email.tab': tab },
  closeOnJoin: true,
});
try {
  setState(produce((draft) => { draft.tab = tab; }));
  closeThread();
} finally {
  interaction.end();
}
```

## Names and attributes

- **DO** use static span names, namespaced by feature (`activity.feed`, `email.list`).
- **DO** limit attributes to ids, categories, and counts or sizes.
- **DON'T** record message content, titles, prompts, or personal data.

Check: the view's local trace is one connected `view.<route id>` trace, shows each phase's duration, and is found by the entity id.
