# Optimistic updates

Read when writing a TanStack mutation, an optimistic update, its rollback, or the refetch after a save.

## Shape (FE-38, FE-49, FE-50)

Mutation options live at module scope like query options; the hook only wraps them.
`onMutate` cancels the affected reads, snapshots them, patches them, and returns the snapshot as context.

```ts
const calendarColorMutationOptions = {
  mutationKey: CALENDAR_COLOR_MUTATION_KEY,
  scope: { id: 'calendar-color' }, // saves reach the server in order
  mutationFn: saveCalendarColor,
  onMutate: async (change) => {
    if (answeringGraphqlCalendarHost()) return { patched: false, previous: undefined };
    const lists = visibleCalendarsOf(change.userId);
    await queryClient.cancelQueries(lists);
    const previous = /* … the calendar's color before … */;
    queryClient.setQueriesData(lists, (c) => withCustomColor(c, change.calendarId, change.color));
    return { patched: true, previous };
  },
  onError: (_e, change, snapshot) => {
    if (!snapshot?.patched || !isLastPendingSaveOf(change.calendarId)) return;
    // … restore snapshot.previous …
  },
  onSettled: (saved, _e, change, snapshot) =>
    (snapshot?.patched || saved?.transport === 'rest') &&
    isLastPendingSave(CALENDAR_COLOR_MUTATION_KEY)
      ? queryClient.invalidateQueries(visibleCalendarsOf(change.userId))
      : undefined,
};
export function useSetCalendarColorMutation() {
  return useMutation(() => calendarColorMutationOptions);
}
```

- **DO** keep rollback state in `onMutate`'s returned context, never in a component.
- **DO** give saves of one setting a shared `scope`, so their requests reach the server in order.
- **DO** let only the last pending save of a target roll back or refetch; an earlier one would overwrite the newer optimistic choice.

```ts
export const isLastPendingSave = (mutationKey: QueryKey) =>
  queryClient.isMutating({ mutationKey }) === 1;
```

- **DON'T** make a temporary optimistic id openable.

## Keep local state through refetches (FE-49)

- **DON'T** let a refetch or optimistic update wipe drafts, scroll anchors, or selections.
- **DON'T** let a refetch that started before a mutation overwrite the mutation's result: `cancelQueries` in `onMutate` before patching.
- **DO** set `reconcile: 'id'` on a list that polls or refetches while pickers or lists over it stay open, so rows keep their identity:

```ts
return useQuery(() => ({
  queryKey: scheduledActionKeys.list.queryKey,
  queryFn: fetchSchedules,
  placeholderData: keepPreviousData,
  reconcile: 'id',
}));
```

## Run a mutation without an owner (FE-59)

Code after an `await` and browser callbacks have no Solid owner.

- **DON'T** call `useMutation` or a mutation hook there or in an event handler.
- **DO** build the mutation from the same module-scope options and execute it:

```ts
export async function recordHistoryView(params: UpsertToHistoryParams) {
  const mutation = queryClient
    .getMutationCache()
    .build(queryClient, upsertToHistoryMutationOptions());
  // onError already restored history; a missed view is not worth reporting.
  void (await catchToResult(async () => await mutation.execute(params)));
}
```

## Trace the save

Put the user-flow span inside the `mutationFn`, so it covers the request and records the outcome.

```ts
async function saveCalendarColor(change: CalendarColorChange) {
  return Telemetry.span('calendar.set_color', async (span) => {
    span.setAttr('calendar.calendar_id', change.calendarId);
    span.setAttr('calendar.transport', host ? 'graphql' : 'rest');
    // … save, then span.setAttr('calendar.color.outcome', kind) …
  });
}
```

Not for GraphQL mutations: the normalized cache rolls them back itself, read [GraphQL cache](graphql-cache.md).
