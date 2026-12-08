# Query and mutation tests

Read when testing a query, a mutation, an optimistic update, or a reactive creator built on TanStack Query.

## Set up a client per test

- **DO** create a new `QueryClient` per test with retries off, and `client.mount()` it when focus or reconnect behavior matters.
- **DO** `unmount()` and `clear()` the client after the test.
- **DO** inject the client and a service port into the code under test instead of `vi.mock` (FE-76 (testing)).
- **DO** run the creator under `createRoot` and dispose it with `onTestFinished`.

```ts
const storage = { listCrmPipelines: async () => ok(shared) };
beforeEach(() => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false /* … */ } } });
  client.mount();
});
function hasPipelines(teamId: Accessor<string | undefined>) {
  return createRoot((dispose) => {
    onTestFinished(dispose);
    return createHasPipelines({ storage, client }, teamId);
  });
}
```

- **DO** seed with `client.setQueryData` on keys from the module's `keys.ts`, never on hand-written arrays.

## Code bound to the shared client

Code that uses the module-scope `queryClient` can't take an injected one.

- **DO** mock the client module with a fresh retry-off client, and mock the service client; those are the two boundary mocks.
- **DO** mount the real hooks with `mountEmailMutation` from `src/lib/queries/email/tests/mutation`, which renders them under a `QueryClientProvider` and disposes them when the test finishes.

```ts
import { mountEmailMutation as mountQueryHooks } from '../../email/tests/mutation';

const client = vi.hoisted(() => ({
  listAgentSessionNotificationSettings: vi.fn(),
  updateAgentSessionNotificationSettings: vi.fn(),
}));
vi.mock('@service-notification/client', () => ({ notificationServiceClient: client }));
vi.mock('../../client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
    }),
  };
});

function setup() {
  const hooks = mountQueryHooks(
    () => ({
      first: useAgentSessionNotificationSettingsMutation(),
      second: useAgentSessionNotificationSettingsMutation(),
    }),
    queryClient
  );
  queryClient.setQueryData(key, []);
  return hooks;
}
```

## Test ordering with a held server

Hand out server answers one at a time with pending promises the test resolves, to cover overlapping writes, an earlier failure under a later choice, and a refetch that starts before a mutation.

```ts
/** A server whose answers the test hands out, one write at a time. */
function heldServer() {
  const pending: ((answer: Answer) => void)[] = [];
  client.updateAgentSessionNotificationSettings.mockImplementation(
    () => new Promise<Answer>((resolve) => pending.push(resolve))
  );
  return {
    sent: () => client.updateAgentSessionNotificationSettings.mock.calls.length,
    answer: (answer: Answer) => pending.shift()?.(answer),
  };
}

it('keeps a later choice when an earlier write fails', async () => {
  const server = heldServer();
  const { first, second } = setup();
  const nothing = first.mutateAsync(NOTHING);
  const whenNeeded = second.mutateAsync(WHEN_NEEDED);
  await vi.waitFor(() => expect(server.sent()).toBe(1));
  server.answer(err([{ code: 'HTTP_ERROR', message: 'failed' }]));
  await expect(nothing).rejects.toBeDefined();
  expect(cached()).toEqual([WHEN_NEEDED]);
  // … answer the second write and assert it stays …
});
```

## Assert the cache (FE-78)

- **DO** assert what the cache holds: the optimistic value before the answer, the rollback after a failure, the later choice surviving an earlier failure, and the error reaching the caller.
- **DON'T** assert only that a mock was called; assert call arguments only when the order of writes is the contract.

## Time and async (FE-77 (testing))

- **DO** assert right after a write: Solid signals update synchronously.
- **DO** use `vi.waitFor` only for work the test can't await.
- **DO** use fake timers (`vi.useFakeTimers`, `vi.advanceTimersByTime`) for polling and debounce.
- **DON'T** sleep on a real `setTimeout` promise.
