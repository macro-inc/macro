import {
  MutationObserver,
  QueryClient,
  useIsFetching,
  useIsMutating,
  useMutation,
  useMutationState,
  useQueries,
} from '@tanstack/solid-query';
import {
  type Accessor,
  createComputed,
  createMemo,
  createRoot,
  createSignal,
  type getListener,
  getOwner,
  type Owner,
} from 'solid-js';
import { afterEach, expect, it } from 'vitest';

// The caches notify their listeners synchronously, so a listener runs inside
// whichever computation updated a mutation or query. Our patch to solid-query
// (in `apps/web/patches`) keeps those reads untracked on both sides: the
// hooks that update the caches (`useMutation`, `useQueries`) and the hooks
// that listen to them (`useMutationState`, `useIsMutating`, `useIsFetching`).
// Without it a live view's computation lists another view's memos as sources
// and keeps that view's tree alive after it is disposed. Each case below pairs
// one patched hook with an unpatched counterpart, so it fails when only that
// hook's half of the patch is missing.

const mutationKey = ['cache-listener-tracking'];
const queryKey = ['cache-listener-tracking'];

let client = new QueryClient();
const disposers: Array<() => void> = [];

type Computation = NonNullable<ReturnType<typeof getListener>>;

afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  client.clear();
  client = new QueryClient();
});

/** Updates a cache from computations that re-run when `version` changes. */
type Writer = (version: Accessor<number>) => void;

/** Listens to a cache, reading memos that depend on `filterVersion`. */
type Reader = (filterVersion: Accessor<number>) => void;

const writers = {
  useMutation: (version) => {
    useMutation(
      () => ({
        mutationKey,
        meta: { version: version() },
        mutationFn: async () => undefined,
      }),
      () => client
    );
  },
  useQueries: (version) => {
    useQueries(
      () => ({
        queries: [
          {
            queryKey: [...queryKey, version()],
            queryFn: () => version(),
            enabled: false,
          },
        ],
      }),
      () => client
    );
  },
  // A mutation observer updated from a tracked scope, without the patch.
  trackedMutationObserver: (version) => {
    const observer = new MutationObserver(client, { mutationKey });
    createComputed(() => {
      observer.setOptions({ mutationKey, meta: { version: version() } });
    });
  },
  trackedQueryWrite: (version) => {
    createComputed(() => {
      client.setQueryData(queryKey, version());
    });
  },
} satisfies Record<string, Writer>;

const readers = {
  useMutationState: (filterVersion) => {
    useMutationState(
      () => ({ filters: { mutationKey, exact: filterVersion() < 0 } }),
      () => client
    );
  },
  useIsMutating: (filterVersion) => {
    useIsMutating(
      () => ({ mutationKey, exact: filterVersion() < 0 }),
      () => client
    );
  },
  useIsFetching: (filterVersion) => {
    useIsFetching(
      () => ({ queryKey, exact: filterVersion() < 0 }),
      () => client
    );
  },
  // An app-level listener that reads its view's state.
  rawMutationCacheListener: (filterVersion) => {
    const filter = createMemo(() => filterVersion());
    const unsubscribe = client.getMutationCache().subscribe(() => filter());
    disposers.push(unsubscribe);
  },
  rawQueryCacheListener: (filterVersion) => {
    const filter = createMemo(() => filterVersion());
    const unsubscribe = client.getQueryCache().subscribe(() => filter());
    disposers.push(unsubscribe);
  },
} satisfies Record<string, Reader>;

type View = { owner: Owner | null; dispose: () => void };

function mount(setup: () => void): View {
  return createRoot((dispose) => {
    disposers.push(dispose);
    setup();
    return { owner: getOwner(), dispose };
  });
}

function computationsOf(owner: Owner | null): Computation[] {
  return (owner?.owned ?? []).flatMap((computation) => [
    computation,
    ...computationsOf(computation),
  ]);
}

function sourcesOwnedBy(computations: Computation[], owner: Owner | null) {
  return computations
    .flatMap((computation) => computation.sources ?? [])
    .filter((source) => 'owner' in source && source.owner === owner).length;
}

it.each([
  ['useMutation', 'rawMutationCacheListener'],
  ['useQueries', 'rawQueryCacheListener'],
  ['trackedMutationObserver', 'useMutationState'],
  ['trackedMutationObserver', 'useIsMutating'],
  ['trackedQueryWrite', 'useIsFetching'],
] as const)("%s does not track %s's reads", (writerName, readerName) => {
  const [filterVersion, setFilterVersion] = createSignal(0);
  const reader = mount(() => readers[readerName](filterVersion));
  const [version, setVersion] = createSignal(0);
  const writer = mount(() => writers[writerName](version));
  const computations = computationsOf(writer.owner);

  setVersion(1);
  const runs = computations.map((computation) => computation.updatedAt);
  setFilterVersion(1);

  expect(computations.length).toBeGreaterThan(0);
  expect(computations.map((computation) => computation.updatedAt)).toEqual(
    runs
  );

  reader.dispose();

  expect(sourcesOwnedBy(computations, reader.owner)).toBe(0);
});
