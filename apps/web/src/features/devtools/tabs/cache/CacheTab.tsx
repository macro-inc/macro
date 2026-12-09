import type { DevtoolsClient, DevtoolsEvent, Json } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazy } from '@core/util/lazy';
import { CACHE_SOURCE } from '@graphql-cache/host/devtools-host';
import { Button, ConfirmDialog, TabSelector, TextField } from '@ui';
import { ResultAsync } from 'neverthrow';
import { createSignal, For, Index, onCleanup, Show, Suspense } from 'solid-js';
import { type EventColumn, EventTable } from '../../components/EventTable';
import { JsonTree } from '../../components/JsonTree';
import { type CacheSnapshot, cacheSnapshotSchema } from '../../core/cache';

/** How often the open tab reads the snapshot again. */
const REFRESH_MS = 2_000;

/** The page's own sync view. It reads the app's state, not the client. */
const CacheSyncDebug = lazy(async () => {
  const module = await import(
    '@app/features/settings/components/cache-sync-debug'
  );
  return { default: module.CacheSyncDebug };
});

const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

/** The field `key` of a `call` event's data, as text. */
function callField(event: DevtoolsEvent, key: string): string {
  const { data } = event;
  if (data === null || typeof data !== 'object' || Array.isArray(data))
    return '';
  const value = data[key];
  return value === undefined || value === null ? '' : String(value);
}

const COLUMNS: EventColumn[] = [
  {
    header: 'Method',
    class: 'w-40',
    cell: (event) => callField(event, 'method'),
  },
  {
    header: 'Operation',
    class: 'w-40',
    cell: (event) => callField(event, 'operation'),
  },
  {
    header: 'ms',
    class: 'w-14 text-right tabular-nums',
    cell: (event) => callField(event, 'ms'),
  },
];

function hostState(snapshot: CacheSnapshot): string {
  if (snapshot.paused) return 'paused';
  if (snapshot.disabled) return 'disabled';
  return snapshot.ready ? 'ready' : 'not ready';
}

function queueState(mutation: NonNullable<CacheSnapshot['queue']>[number]) {
  if (mutation.superseded) return 'superseded';
  return mutation.leaseExpiresAtMs === null ? 'queued' : 'claimed';
}

/** Asks the host for the cached variants of one field of a query. */
function QueryInspector(props: { client: DevtoolsClient }) {
  const [query, setQuery] = createSignal('');
  const [path, setPath] = createSignal('');
  const [outcome, setOutcome] = createSignal<{
    failed: boolean;
    value: Json;
  }>();

  const run = async (action: 'inspectQuery' | 'inspectQueryVariants') => {
    const fields = path().split('.').filter(Boolean);
    const args = { query: query(), path: fields.map((field) => ({ field })) };
    const result = await ResultAsync.fromPromise(
      props.client.act(CACHE_SOURCE, action, args),
      errorMessage
    );
    setOutcome(
      result.match(
        (value) => ({ failed: false, value }),
        (message) => ({ failed: true, value: message })
      )
    );
  };

  return (
    <div class="flex flex-col gap-2 p-2">
      <TextField value={query()} onChange={setQuery}>
        <TextField.Label>GraphQL query</TextField.Label>
        <TextField.TextArea
          autoResize
          class="font-mono text-xs"
          placeholder="query Me { user { id name } }"
        />
      </TextField>
      <TextField value={path()} onChange={setPath}>
        <TextField.Label>Field path</TextField.Label>
        <TextField.Input class="font-mono text-xs" placeholder="user.name" />
      </TextField>
      <div class="flex items-center gap-1">
        <For
          each={
            [
              ['inspectQuery', 'Inspect values'],
              ['inspectQueryVariants', 'List variables'],
            ] as const
          }
        >
          {([action, label]) => (
            <Button
              variant="secondary"
              size="xs"
              disabled={props.client.kind === 'file'}
              onClick={() => fireAndForget(run(action), 'devtools')}
            >
              {label}
            </Button>
          )}
        </For>
      </div>
      <Show when={outcome()}>
        {(shown) => (
          <div data-testid="cache-inspection">
            <Show when={shown().failed}>
              <p class="text-failure">The inspection failed.</p>
            </Show>
            <JsonTree value={shown().value} />
          </div>
        )}
      </Show>
    </div>
  );
}

/**
 * The GraphQL cache: the host's state, its calls and announcements, its
 * mutation queue, a query inspector and the cache sync.
 */
export default function CacheTab(props: { client: DevtoolsClient }) {
  /** `undefined` until the first read; `null` when the client has no cache snapshot. */
  const [snapshot, setSnapshot] = createSignal<CacheSnapshot | null>();
  const [section, setSection] = createSignal('operations');
  const [confirming, setConfirming] = createSignal(false);
  const [clearFailure, setClearFailure] = createSignal<string>();
  // A capture file holds what the source reported. It has no cache to change.
  const live = () => props.client.kind !== 'file';

  const refresh = async () => {
    const read = await ResultAsync.fromPromise(
      props.client.snapshot(CACHE_SOURCE),
      errorMessage
    );
    const parsed = cacheSnapshotSchema.safeParse(read.unwrapOr(null));
    setSnapshot(parsed.success ? parsed.data : null);
  };
  fireAndForget(refresh(), 'devtools');
  if (live()) {
    const timer = setInterval(
      () => fireAndForget(refresh(), 'devtools'),
      REFRESH_MS
    );
    onCleanup(() => clearInterval(timer));
  }

  const clear = async () => {
    setConfirming(false);
    const result = await ResultAsync.fromPromise(
      props.client.act(CACHE_SOURCE, 'clear'),
      errorMessage
    );
    setClearFailure(result.match(() => undefined, String));
    await refresh();
  };

  const facts = (shown: CacheSnapshot): [string, string | null][] => [
    ['Backend', shown.backend],
    ['State', hostState(shown)],
    ['Client', shown.clientId],
    ['Revision', shown.revision],
    ['Storage generation', shown.storageGeneration],
  ];

  return (
    <div class="flex min-h-0 flex-1 flex-col text-xs">
      <section
        aria-label="Host"
        class="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-b border-edge-muted p-2"
      >
        <Show
          when={snapshot()}
          fallback={
            <p class="flex-1 text-ink-muted">
              {snapshot() === null
                ? 'This client has no cache state to show.'
                : 'Loading the cache state.'}
            </p>
          }
        >
          {(shown) => (
            <dl class="flex min-w-0 flex-1 flex-wrap gap-x-4 gap-y-1">
              <Index each={facts(shown())}>
                {(fact) => (
                  <div class="flex min-w-0 gap-1">
                    <dt class="text-ink-muted">{fact()[0]}</dt>
                    <dd class="truncate font-mono">{fact()[1] ?? 'unknown'}</dd>
                  </div>
                )}
              </Index>
            </dl>
          )}
        </Show>
        <Button
          variant="secondary"
          size="xs"
          disabled={!live() || snapshot()?.backend === 'noop'}
          onClick={() => setConfirming(true)}
        >
          Clear cache
        </Button>
        {/* Controlled, not `confirmDialog`: a devtools page of its own has no
            host for imperative dialogs. */}
        <ConfirmDialog
          open={confirming()}
          onOpenChange={setConfirming}
          title="Clear the cache?"
          body="This deletes every cached record on this device. The app loads them from the server again."
          confirmLabel="Clear cache"
          tone="danger"
          onConfirm={() => fireAndForget(clear(), 'devtools')}
        />
        <Show when={clearFailure()}>
          {(message) => (
            <p class="w-full text-failure">The clear failed: {message()}</p>
          )}
        </Show>
      </section>
      <TabSelector.Root
        value={section()}
        onChange={setSection}
        class="flex min-h-0 flex-1 flex-col"
      >
        <TabSelector class="shrink-0 border-b border-edge-muted px-2 py-1">
          <TabSelector.List aria-label="Cache sections">
            <TabSelector.Tab value="operations">Operations</TabSelector.Tab>
            <TabSelector.Tab value="queue">
              Mutation queue ({snapshot()?.queue?.length ?? 0})
            </TabSelector.Tab>
            <TabSelector.Tab value="inspector">Query inspector</TabSelector.Tab>
            <TabSelector.Tab value="sync">Sync</TabSelector.Tab>
          </TabSelector.List>
        </TabSelector>
        <TabSelector.Panel
          value="operations"
          class="flex min-h-0 flex-1 flex-col"
        >
          <EventTable
            client={props.client}
            source={CACHE_SOURCE}
            columns={COLUMNS}
          />
        </TabSelector.Panel>
        <TabSelector.Panel value="queue" class="min-h-0 flex-1 overflow-auto">
          <Show
            when={snapshot()?.queue}
            fallback={
              <p class="p-2 text-ink-muted">
                This host did not list its queue.
              </p>
            }
          >
            {(queue) => (
              <ul>
                <For
                  each={queue()}
                  fallback={
                    <li class="p-2 text-ink-muted">The queue is empty.</li>
                  }
                >
                  {(mutation) => (
                    <li
                      data-testid="cache-queued-mutation"
                      class="flex gap-2 border-b border-edge-muted px-2 py-0.5 font-mono"
                    >
                      <span class="min-w-0 flex-1 truncate">
                        {mutation.operationName ?? 'unnamed'}
                      </span>
                      <span class="truncate text-ink-muted">
                        {mutation.transactionId}
                      </span>
                      <span class="w-20 shrink-0">{queueState(mutation)}</span>
                    </li>
                  )}
                </For>
              </ul>
            )}
          </Show>
        </TabSelector.Panel>
        <TabSelector.Panel
          value="inspector"
          class="min-h-0 flex-1 overflow-auto"
        >
          <QueryInspector client={props.client} />
        </TabSelector.Panel>
        <TabSelector.Panel
          value="sync"
          class="min-h-0 flex-1 overflow-auto p-2"
        >
          <Show
            when={props.client.kind === 'local'}
            fallback={<JsonTree value={snapshot()?.sync ?? null} />}
          >
            <Suspense
              fallback={<p class="text-ink-muted">Loading the sync.</p>}
            >
              <CacheSyncDebug />
            </Suspense>
          </Show>
        </TabSelector.Panel>
      </TabSelector.Root>
    </div>
  );
}
