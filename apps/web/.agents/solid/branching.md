# Branching in JSX

Read when a component renders different content for different states, or must narrow a union inside JSX.

## Pick the control-flow component

- **DO** use `<Switch>`/`<Match>` for two or more exclusive branches.
- **DO** use `<Show>` for one optional element.
- **DO** write the default arm as `<Match when={true}>`, last.
- **DON'T** chain nested `<Show fallback={<Show …>}>` to express exclusive states.
- **DON'T** call ts-pattern `match()` inside JSX; branch with `<Switch>` there and keep `match()` for values.
- **DON'T** nest ternaries in JSX; use `<Switch>` or a named accessor.

```tsx
<Switch>
  <Match when={collection.state().kind === 'loading'}>{props.loadingContent}</Match>
  {/* … other states */}
  <Match when={true}>
    <ListViewport items={collection.items()} /* … */ />
  </Match>
</Switch>
```

## Narrow a union in a branch

- **DO** pass the narrowed value, or `undefined`, to `when`, and read it from a keyed callback child.
- **DON'T** cast inside the branch after testing a discriminant; the callback's argument is already narrowed.

```tsx
<ListViewport items={collection.items()} /* … */>
  {(row) => (
    <Switch>
      <Match when={row.kind === 'entity' ? row : undefined}>
        {(item) => <ProjectRow rowId={item().id} row={item().entity} /* … */ />}
      </Match>
      {/* … other row kinds */}
    </Switch>
  )}
</ListViewport>
```

## Guards still run eagerly

- **DON'T** rely on a `<Show>` or `<Match>` to guard a read in a `createMemo` or the component body; those run before the branch decides.
- **DO** gate such a read itself, for example on `query.isSuccess` or `queryReadyGate(query)`.
