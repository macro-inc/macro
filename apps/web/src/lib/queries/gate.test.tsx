import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
  type UseQueryResult,
  useQuery,
} from '@tanstack/solid-query';
import { type Accessor, createSignal, Suspense } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { queryReadyGate } from './gate';

const clients: QueryClient[] = [];
afterEach(() => {
  cleanup();
  for (const client of clients.splice(0)) client.clear();
  onlineManager.setOnline(true);
});

function mount(options: {
  enabled?: boolean;
  initialData?: string;
  queryFn?: () => Promise<string>;
  /** Read through a narrow feature contract instead of the TanStack result. */
  contract?: boolean;
  /** Options that change while the query is mounted. */
  meta?: Accessor<number>;
}) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  clients.push(client);
  const request = options.queryFn ?? vi.fn(() => new Promise<string>(() => {}));
  let query: UseQueryResult<string> | undefined;
  let suspensions = 0;
  function Suspended() {
    suspensions++;
    return <div data-testid="suspended" />;
  }
  function View() {
    query = useQuery(() => ({
      queryKey: ['gate-test'],
      queryFn: request,
      enabled: options.enabled,
      initialData: options.initialData,
      meta: options.meta && { version: options.meta() },
    }));
    const result = query;
    const contract: {
      readonly isPending: boolean;
      readonly data: string | undefined;
    } = result;
    return (
      <div data-testid="content">
        {options.contract
          ? queryReadyGate(contract)
            ? contract.data
            : 'pending'
          : queryReadyGate(result)
            ? result.data
            : 'pending'}
      </div>
    );
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Suspense fallback={<Suspended />}>
        <View />
      </Suspense>
    </QueryClientProvider>
  ));
  return {
    client,
    request,
    query: () => query!,
    suspensions: () => suspensions,
  };
}

function expectContent(text: string) {
  expect(screen.queryByTestId('suspended')).toBeNull();
  expect(screen.getByTestId('content').textContent).toBe(text);
}

describe('queryReadyGate', () => {
  it('does not suspend for an initially disabled query', () => {
    const h = mount({ enabled: false });
    expect(h.query().isPending).toBe(true);
    expect(h.query().isLoading).toBe(false);
    expectContent('pending');
    expect(h.request).not.toHaveBeenCalled();
  });

  it('does not suspend for an offline/paused initial query', () => {
    onlineManager.setOnline(false);
    const h = mount({});
    expect(h.query().fetchStatus).toBe('paused');
    expect(h.query().isLoading).toBe(false);
    expectContent('pending');
    expect(h.request).not.toHaveBeenCalled();
  });

  it('renders immediately while loading, then updates when data arrives', async () => {
    const response = Promise.withResolvers<string>();
    mount({ queryFn: () => response.promise });
    expectContent('pending');
    response.resolve('loaded');
    await waitFor(() => expectContent('loaded'));
  });

  it('keeps cached data visible during background refetch and after refetch failure', async () => {
    const response = Promise.withResolvers<string>();
    const h = mount({ initialData: 'cached', queryFn: () => response.promise });
    expectContent('cached');
    response.reject(new Error('Offline'));
    await waitFor(() => expect(h.query().isError).toBe(true));
    expectContent('cached');
  });

  it('returns no data after an initial failure without suspending the caller', async () => {
    const h = mount({
      queryFn: async () => {
        throw new Error('Offline');
      },
    });
    await waitFor(() => expect(h.query().isError).toBe(true));
    expectContent('pending');
  });

  it('keeps the caller on screen as the options of a query whose first load failed change', async () => {
    const [meta, setMeta] = createSignal(0);
    const h = mount({
      meta,
      queryFn: async () => {
        throw new Error('Not found');
      },
    });
    await waitFor(() => expect(h.query().isError).toBe(true));
    setMeta(1);
    setMeta(2);
    await waitFor(() => expectContent('pending'));
    expect(h.suspensions()).toBe(0);
  });

  it('gates a narrow query contract the same way', async () => {
    const response = Promise.withResolvers<string>();
    mount({ contract: true, queryFn: () => response.promise });
    expectContent('pending');
    response.resolve('loaded');
    await waitFor(() => expectContent('loaded'));
  });

  it('recognizes falsy cached values as available', () => {
    mount({ enabled: false, initialData: '' });
    expectContent('');
  });
});
