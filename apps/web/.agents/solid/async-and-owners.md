# Async work and owners

Read when writing an async handler or helper, starting a promise nobody awaits, or running code in an observer, timer, listener, or after an `await`.

## Shape of an async helper

- **DO** guard once at the top with an early return for missing or invalid state (FE-15).
- **DO** `await` the work and branch on `isErr()`; fallible calls return a `Result`, not a thrown error (FE-12).
- **DON'T** write `.then()` chains or wrap a `Result`-returning call in `try`/`catch`.
- **DO** give a multi-step async helper a name that says what it does (FE-13).
- **DON'T** float a promise: `await` it, return it, or pass it to `fireAndForget` (FE-13).
- **DON'T** use `void promise` to silence the lint; `void` handles nothing.

```ts
export async function discardReplyDraft(
  deps: DiscardReplyDraftDeps,
  messageId: string,
  draft: Pick<EmailMessage, 'db_id' /* … */>
) {
  const draftId = draft.db_id;
  if (!draftId) return false;
  // …
  if (deleted.isErr()) {
    deps.notices.feedback.failure(t('emailThread.deleteDraftFailed'));
    fireAndForget(deps.refresh(), 'email-thread.discard-reply-draft');
    return false;
  }
  // …
}
```

## Results nobody needs

- **DO** send a promise whose result nobody needs to `fireAndForget(promise, surface)` from `@core/util/fireAndForget`; it reports a rejection to `Telemetry.error` and ignores cache navigation cancellations.
- **DON'T** use `fireAndForget` for a failure that needs recovery, such as resetting state or showing the feature's toast; handle that where the work starts.
- **DO** call `cancelQueries`, `invalidateQueries`, `refetchQueries`, `resetQueries`, `prefetchQuery`, and `prefetchInfiniteQuery` bare: without `throwOnError` they cannot reject.

## Code without an owner

Observer, timer, and listener callbacks, and any code after an `await`, run with no Solid owner (FE-59).
`onCleanup` there never runs, and any computation created there, even a `cond && value` prop read, leaks.

- **DO** wait for an element with `onElementConnect` from `@core/util/onElementConnect`, which calls back under the caller's owner.
- **DON'T** create an observer or computation inside a bare `requestAnimationFrame`, `setTimeout`, or `MutationObserver` callback.
- **DO** register cleanup for resources made at setup (plugins, debounced saves) at setup time, not inside a later callback.

```ts
onElementConnect(header, () => {
  const observer = new IntersectionObserver(/* … */);
  observer.observe(header);
  onCleanup(() => observer.disconnect()); // ✅ runs: the owner is the component
});
```

## Mutations after an `await` or in a handler

- **DON'T** call a query or mutation hook in a handler or after an `await`; it has no owner there (FE-59).
- **DO** build the mutation from its module-scope options through the mutation cache and execute it directly.

```ts
export async function recordHistoryView(params: UpsertToHistoryParams) {
  const mutation = queryClient
    .getMutationCache()
    .build(queryClient, upsertToHistoryMutationOptions());
  // awaited: `void` only discards a Result nobody reads
  void (await catchToResult(async () => await mutation.execute(params)));
}
```

Not for converting between promises and `Result`: read [results and errors](../architecture/results-and-errors.md).
