# Memo identity and large result walks

Read when a memo builds an array or object that a control consumes, when a setter feeds back into its own input, or when code walks a whole large query result.

## Keep derived arrays and objects stable

A prop that looks like a plain string can come from an accessor that rereads a whole editor state.
A fresh `options` array makes a Kobalte `Select` re-assert its selection and call `onChange`; if that write rebuilds its own input, the loop ends in a stack overflow (FE-58 (solid)).

- **DO** build an array or object in a `createMemo`, and read each of its inputs through its own memo, so the result keeps its identity when unrelated state changes.
- **DON'T** pass a control an accessor that returns a new array on every read, such as `() => list().filter(…)`.

```ts
// ✅ the filtered list is only rebuilt when calendarOptions changes
const primaryCalendarOptions = createMemo(() =>
  options.calendarOptions().filter((option) => option.isPrimary === true)
);
const availableCalendarOptions = () =>
  restrictsCalendars() ? primaryCalendarOptions() : options.calendarOptions();
```

## Setters write nothing when nothing changed

- **DO** compare in the setter and return early when the new value equals the current one.
- **DO** normalize both sides before comparing, so an equivalent answer in another order is a no-op.

```ts
const setReminderMinutes = (minutes: number[]) => {
  const normalized = normalizedReminderMinutes(minutes);
  if (arraysEqual(normalized, normalizedReminderMinutes(reminderMinutes()))) {
    return; // ✅ an answer that changes nothing writes nothing
  }
  setReminderEdits(normalized);
  notifyChange();
};

// a whole-record setter ends the same way:
if (sameEditorFields(current, value)) return;
replaceState(value);
```

## Walk large query results without tracking every field

Large means thousands of rows, or rows with nested arrays.
A query result is a store proxy: each field read in a tracked scope creates a signal, which can cost several times the list's own memory (FE-75 (solid)).

- **DO** read a whole-result walk from `unwrap(query.data)` (`solid-js/store`), after gating on `queryReadyGate(query)`.
- **DO** know that `unwrap(query.data)` still tracks `data` itself, which a query without `reconcile` replaces on every update, so the walk reruns.
- **DON'T** `unwrap` a `reconcile` query: it patches rows in place, so an unwrapped walk misses updates.
- **DO** read a `reconcile` query through `querySnapshot(query.data)` from `@graphql-cache/exchange/live-query`, or keep the reads tracked.
- **DO** compare rows by identity when reading a normalized-cache snapshot: unchanged rows keep their objects.
- **DO** pass plain records to Soup mappers (`plainSoupRecord`), never store proxies.

```ts
const joinedByName = createMemo(() => {
  if (!queryReadyGate(joinedQuery)) return undefined;
  const byName = new Map<string, string[]>();
  for (const { id, name } of unwrap(joinedQuery.data)) {
    // … group ids by name
  }
  return byName;
});
```
