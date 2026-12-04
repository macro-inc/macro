import {
  QueryClient,
  useIsFetching,
  useIsMutating,
  useMutation,
  useMutationState,
} from '@tanstack/solid-query';
import {
  createComputed,
  createRoot,
  createSignal,
  getListener,
  getOwner,
  type Owner,
} from 'solid-js';
import { afterEach, expect, it } from 'vitest';

// The cache notifies its listeners synchronously, so a mutation-state reader's
// callback runs inside whichever computation updated a mutation or query. Our
// patch to solid-query (in `apps/web/patches`) keeps those reads
// untracked; without it a live view's computation lists another view's memos
// as sources and keeps that view's tree alive after it is disposed.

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

type LiveView = {
  computations: Computation[];
  bump: () => void;
};

/** A view whose mutation options and query writes change with a signal. */
function mountLiveView(): LiveView {
  const computations: Computation[] = [];
  const [version, setVersion] = createSignal(0);
  const remember = () => {
    const listener = getListener();
    if (listener && !computations.includes(listener)) {
      computations.push(listener);
    }
  };
  createRoot((dispose) => {
    disposers.push(dispose);
    useMutation(
      () => {
        remember();
        return {
          mutationKey,
          meta: { version: version() },
          mutationFn: async () => undefined,
        };
      },
      () => client
    );
    createComputed(() => {
      remember();
      client.setQueryData(queryKey, version());
    });
  });
  return { computations, bump: () => setVersion((value) => value + 1) };
}

/** A view that reads mutation and fetch state, with reactive filters. */
function mountReaderView(filterVersion: () => number) {
  return createRoot((dispose) => {
    const owner = getOwner();
    useMutationState(
      () => ({ filters: { mutationKey, exact: filterVersion() < 0 } }),
      () => client
    );
    useIsMutating(
      () => ({ mutationKey, exact: filterVersion() < 0 }),
      () => client
    );
    useIsFetching(
      () => ({ queryKey, exact: filterVersion() < 0 }),
      () => client
    );
    return { owner, dispose };
  });
}

function sourcesOwnedBy(view: LiveView, owner: Owner | null): number {
  return view.computations
    .flatMap((computation) => computation.sources ?? [])
    .filter((source) => 'owner' in source && source.owner === owner).length;
}

it("does not make a live view's computations depend on another view's mutation-state filters", () => {
  const live = mountLiveView();
  const [filterVersion, setFilterVersion] = createSignal(0);
  const reader = mountReaderView(filterVersion);
  disposers.push(reader.dispose);

  live.bump();
  const runs = live.computations.map((computation) => computation.updatedAt);
  setFilterVersion(1);

  expect(live.computations).toHaveLength(2);
  expect(live.computations.map((computation) => computation.updatedAt)).toEqual(
    runs
  );
});

it("does not keep a disposed reader view's memos as sources of a live view", () => {
  const live = mountLiveView();
  const reader = mountReaderView(() => 0);

  live.bump();
  reader.dispose();

  expect(live.computations).toHaveLength(2);
  expect(sourcesOwnedBy(live, reader.owner)).toBe(0);
});
