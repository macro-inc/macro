# URL state

Read when a view keeps state in the URL, or when renaming, moving, or retiring a route or route id.

URL state round-trips every field, and a renamed or removed route keeps old links and saved split layouts working (FE-51).

## Search namespaces

- **DO** declare a pane's URL state as a search namespace: a `{ namespace, schema, defaults }` object with a zod schema.
- **DO** list the namespace in the route's `search` array.
- **DO** read and write it with `createSearchParams(namespace)` (`@app/lib/split-router`) in the route view, and pass values and setters down as props.
- **DO** write transient changes (a tab, a filter, a scope) with `{ history: 'replace' }`, so Back doesn't step through them.

```ts
export const activitySearch = {
  namespace: 'activity',
  schema: z.object({ scope: z.enum(['mine', 'team']) }),
  defaults: { scope: 'mine' as ActivityScope },
};
```

```tsx
const [search, setSearch] = createSearchParams(activitySearch);
<MyActivityView
  scope={search.scope}
  onScopeChange={(scope) => setSearch({ scope }, { history: 'replace' })}
/>
```

## Test the round trip

- **DO** build a codec with `createSearchParamsCodec(namespace)` (`@app/lib/split-router`) and test that every field value serializes and parses back unchanged.
- **DO** test that a missing or invalid value falls back to the default and reports `valid: false` when it was invalid.

```ts
export const reviewsTabSearchCodec = createSearchParamsCodec(reviewsTabSearch);

it.each(['all', 'authored', 'assigned', 'involving', 'review_requests'] as const)(
  'round-trips the %s tab',
  (tab) => {
    const encoded = reviewsTabSearchCodec.serialize({ tab });
    expect(reviewsTabSearchCodec.parse(encoded)).toEqual({ value: { tab }, valid: true });
  }
);

it('defaults to involving for invalid or missing tabs', () => {
  expect(reviewsTabSearchCodec.parse({})).toEqual({ value: { tab: 'involving' }, valid: true });
  expect(reviewsTabSearchCodec.parse({ tab: ['invalid'] })).toEqual({
    value: { tab: 'involving' },
    valid: false,
  });
});
```

## Rename a path

- **DO** keep the old path in the route's `aliases` when you rename it.

```ts
export const routineCreateRoute = defineRoute({
  id: ROUTINE_CREATE_ROUTE_ID,
  path: 'routines/new',
  aliases: ['routine/new', 'automation/new'],
  claim: () => ({ namespace: 'component', id: 'routines' }),
});
```

## Retire a route

Saved split layouts and old links hold route ids, so a retired id must still resolve.

- **DON'T** delete a route id that saved layouts may hold.
- **DO** keep the retired route's `defineRoute` and add a redirect for it in the app's split router middleware (`app-middleware.ts`).

```ts
function redirectRetiredCrmDatabases({ to, redirect }: SplitRouterMiddlewareContext) {
  const leaf = to.location.route.matches.at(-1)?.id;
  if (!leaf || !isCrmRetiredDatabasesRoute(leaf)) return;
  const destination = retiredCrmDatabasesPath(routeParams(to.location.route));
  return destination ? redirect(destination) : undefined;
}
```
