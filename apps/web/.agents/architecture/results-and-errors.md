# Results and errors

Read when writing a call that can fail, wrapping throwing code, defining an error type, or crossing between `Result` and TanStack Query.

Fallible calls in `apps/web` and `packages/` return neverthrow `Result` or `ResultAsync` (FE-36).
`packages/sdk` throws `MacroApiError`, and `services/` Bun and Worker code throws; this page does not apply there.

## Error types

- **DO** define new errors as `{ kind }` unions, with only the fields a caller reads.
- **DO** keep transport errors as `ResultError<Code>[]` (from `@core/util/result`), so retry and auth code can read the codes.
- **DON'T** return bare strings or `Error` instances as the error type of a new API.

```ts
export type PasskeyFailure = { kind: 'passkey-failed'; message: string };
```

## Reading a Result

- **DO** return early on `isErr()`, then read `r.value`; TypeScript has narrowed it.
- **DO** chain dependent steps with `andThen` and translate errors with `mapErr`.
- **DON'T** wrap a `Result`-returning call in `try`/`catch`; it does not throw.
- **DON'T** call `_unsafeUnwrap` outside tests.

```ts
const json = parseJson(raw);
if (json.isErr()) return undefined;
const parsed = storedTargetSchema.safeParse(json.value);
return parsed.success ? parsed.data : undefined;
```

## Entering from throwing code

Pick the helper by what you are wrapping.

- **A promise:** `ResultAsync.fromPromise(promise, toError)`, with a function that maps the rejection to your `{ kind }` error.
- **A synchronous function that throws:** `Result.fromThrowable(fn)`, defined once at module scope.
- **Legacy code that throws `ThrownResultError` or arbitrary errors:** `catchToResult(() => work())` from `@core/util/result`, which returns `ResultError[]`.

```ts
return ResultAsync.fromPromise(
  invoke<Record<string, unknown>>('whatsapp_passkey_authenticate', { /* … */ }),
  passkeyFailure // → { kind: 'passkey-failed', message }
);

const parseJson = Result.fromThrowable((json: string): unknown => JSON.parse(json));
```

## Crossing into TanStack Query (FE-37)

A `queryFn` or `mutationFn` must throw for TanStack Query to see a failure.

- **DO** cross with `throwOnErr(() => call())` from `@core/util/result`; it throws a `ThrownResultError` that carries the codes retry and auth handling read.
- **DON'T** throw a raw `Error` built from the result, or unwrap by hand.
- **DO** come back with `catchToResult` when code outside the query needs the `Result` again.

```ts
queryFn: ({ signal }) => throwOnErr(() => listTaskTemplates(teamId, signal)),

mutationFn: async (input) => {
  const created = await throwOnErr(() => createTaskTemplate(input.body));
  return created;
},
```

## Result in async code

- **DO** keep `Result` and `ResultAsync` intact from the call to the caller; convert only with the helpers above (FE-14).
- **DON'T** write ad hoc conversions such as `new Promise` around a `Result`, or `.then()` that rethrows.
- **DO** `await` a `ResultAsync` and branch on `isErr()`, like any other `Result` (FE-12).
- **DO** handle the failure where the work starts when it needs recovery (reset state, the feature's toast), and send only results nobody needs to `fireAndForget`.

```ts
const deleted = await ResultAsync.fromPromise(
  deleteDraftForDiscard(deps.drafts, { draftId /* … */ }),
  (cause) => ({ kind: 'delete-failed' as const, cause })
);
if (deleted.isErr()) {
  deps.notices.feedback.failure(t('emailThread.deleteDraftFailed')); // recovery here
  fireAndForget(deps.refresh(), 'email-thread.discard-reply-draft'); // nobody needs this result
  return false;
}
```
