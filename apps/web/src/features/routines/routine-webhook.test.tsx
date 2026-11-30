import { type Span, Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { onlineManager, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createSignal, Show } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RoutineWebhookUrl } from './components/routine-webhook-url';
import { scheduledActionKeys } from './queries/keys';
import { createRoutineWebhook } from './queries/webhook';

const client = vi.hoisted(() => ({
  getWebhook: vi.fn(),
  mintWebhook: vi.fn(),
  removeWebhook: vi.fn(),
}));
vi.mock('@service-scheduled-action/client', () => ({
  scheduledActionClient: client,
}));
const operations = vi.hoisted(
  () =>
    [] as {
      name: string;
      attributes: unknown;
      runs: number;
      failed: boolean;
      outcome: string | undefined;
    }[]
);
vi.mock('@app/observability/ui-operation', () => ({
  startUiOperation: (name: string, options: { attributes?: unknown } = {}) => {
    const record = {
      name,
      attributes: options.attributes,
      runs: 0,
      failed: false,
      outcome: undefined as string | undefined,
    };
    operations.push(record);
    return {
      span: {
        error: () => {
          record.failed = true;
        },
      },
      run: <T,>(work: () => T) => {
        record.runs += 1;
        return work();
      },
      afterPaint: () => {
        record.outcome = 'success';
      },
      finish: (outcome = 'success') => {
        record.outcome = outcome;
      },
    };
  },
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});

const WEBHOOK = { hookId: 'hook-1', createdAt: '2026-11-07T09:00:00Z' };
const URL = 'https://example.test/scheduled-action/hooks/hook-2';

function Panel() {
  const webhook = createRoutineWebhook(() => 'routine');
  return <RoutineWebhookUrl state={webhook()} />;
}

function mount() {
  return render(() => (
    <QueryClientProvider client={queryClient}>
      <Panel />
    </QueryClientProvider>
  ));
}

/** A span that records its name and whether it was marked failed. */
class RecordedSpan implements Span {
  failed = false;

  constructor(readonly name: string) {}
  span<T>(name: string, operation: (span: Span) => Promise<T>): Promise<T>;
  span(name: string): Span;
  span<T>(
    name: string,
    operation?: (span: Span) => Promise<T>
  ): Span | Promise<T> {
    const child = new RecordedSpan(name);
    if (name.startsWith('routine.webhook.')) requests.push(child);
    return operation ? operation(child) : child;
  }
  run<T>(operation: () => T): T {
    return operation();
  }
  setAttr() {}
  event() {}
  error() {
    this.failed = true;
  }
  traceparent() {
    return undefined;
  }
  injectTraceHeaders() {}
  end() {}
}

/** The request spans the module starts. */
const requests: RecordedSpan[] = [];
const ROOT_SPAN = new RecordedSpan('test');

beforeEach(() => {
  vi.spyOn(Telemetry, 'span').mockImplementation(
    ROOT_SPAN.span.bind(ROOT_SPAN)
  );
});

afterEach(() => {
  vi.mocked(Telemetry.span).mockRestore();
  onlineManager.setOnline(true);
  operations.length = 0;
  requests.length = 0;
  queryClient.clear();
  for (const fn of Object.values(client)) fn.mockReset();
});

it('makes a URL and shows it with its secret only until the panel closes', async () => {
  client.getWebhook.mockResolvedValue(ok({}));
  client.mintWebhook.mockResolvedValue(
    ok({
      hookId: 'hook-2',
      url: URL,
      secret: 'mrw_secret',
      createdAt: '2026-11-15T09:00:00Z',
    })
  );
  const panel = mount();

  fireEvent.click(await screen.findByRole('button', { name: 'Create URL' }));

  const shown = await screen.findByRole('textbox', { name: 'Webhook URL' });
  expect((shown as HTMLInputElement).value).toBe(URL);
  const secret = screen.getByRole('textbox', { name: 'Secret' });
  expect((secret as HTMLInputElement).value).toBe('mrw_secret');
  expect(screen.getByText(/Authorization: Bearer mrw_secret/)).toBeTruthy();
  expect(screen.getByText(/won’t be shown again/)).toBeTruthy();
  panel.unmount();

  mount();
  expect(await screen.findByRole('button', { name: 'New URL' })).toBeTruthy();
  expect(screen.queryByRole('textbox', { name: 'Webhook URL' })).toBeNull();
  expect(screen.queryByText(/mrw_secret/)).toBeNull();
});

it('forgets a secret minted after its panel closed, while the routine stays open', async () => {
  client.getWebhook.mockResolvedValue(ok({}));
  let answer: (value: unknown) => void = () => {};
  client.mintWebhook.mockReturnValue(
    new Promise((resolve) => {
      answer = resolve;
    })
  );
  const [open, setOpen] = createSignal(true);
  function Routine() {
    const webhook = createRoutineWebhook(() => 'routine');
    return (
      <Show when={open()}>
        <RoutineWebhookUrl state={webhook()} />
      </Show>
    );
  }
  render(() => (
    <QueryClientProvider client={queryClient}>
      <Routine />
    </QueryClientProvider>
  ));

  fireEvent.click(await screen.findByRole('button', { name: 'Create URL' }));
  setOpen(false);
  answer(
    ok({
      hookId: 'hook-2',
      url: URL,
      secret: 'mrw_secret',
      createdAt: '2026-11-15T09:00:00Z',
    })
  );
  await waitFor(() =>
    expect(
      queryClient.getQueryData(
        scheduledActionKeys.webhook({ scheduleId: 'routine' }).queryKey
      )
    ).toMatchObject({ hookId: 'hook-2' })
  );

  setOpen(true);
  expect(await screen.findByRole('button', { name: 'New URL' })).toBeTruthy();
  expect(screen.queryByRole('textbox', { name: 'Webhook URL' })).toBeNull();
});

it('deletes the URL', async () => {
  client.getWebhook.mockResolvedValue(ok({ webhook: WEBHOOK }));
  client.removeWebhook.mockResolvedValue(ok(undefined));
  mount();

  fireEvent.click(await screen.findByRole('button', { name: 'Delete URL' }));

  expect(
    await screen.findByRole('button', { name: 'Create URL' })
  ).toBeTruthy();
  expect(client.removeWebhook).toHaveBeenCalledWith('routine');
});

it('a read that began before the delete never brings the URL back', async () => {
  client.getWebhook.mockResolvedValueOnce(ok({ webhook: WEBHOOK }));
  client.removeWebhook.mockResolvedValue(ok(undefined));
  mount();
  await screen.findByRole('button', { name: 'Delete URL' });

  let late: (value: unknown) => void = () => {};
  client.getWebhook.mockReturnValue(
    new Promise((resolve) => {
      late = resolve;
    })
  );
  const refetch = queryClient.refetchQueries({
    queryKey: scheduledActionKeys.webhook({ scheduleId: 'routine' }).queryKey,
  });
  fireEvent.click(screen.getByRole('button', { name: 'Delete URL' }));
  await screen.findByRole('button', { name: 'Create URL' });
  late(ok({ webhook: WEBHOOK }));
  await refetch;

  expect(screen.getByRole('button', { name: 'Create URL' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Delete URL' })).toBeNull();
});

it('keeps the URL on screen when a refetch fails', async () => {
  client.getWebhook.mockResolvedValueOnce(ok({ webhook: WEBHOOK }));
  mount();
  await screen.findByRole('button', { name: 'Delete URL' });

  client.getWebhook.mockResolvedValue(err([{ code: 'INTERNAL', message: '' }]));
  await queryClient.refetchQueries({
    queryKey: scheduledActionKeys.webhook({ scheduleId: 'routine' }).queryKey,
  });

  await waitFor(() => expect(screen.getByRole('alert')).toBeTruthy());
  expect(screen.getByRole('button', { name: 'Delete URL' })).toBeTruthy();
});

it('traces a URL change from its click until it settles, after its panel closed too', async () => {
  client.getWebhook.mockResolvedValue(ok({ webhook: WEBHOOK }));
  client.removeWebhook.mockResolvedValue(ok(undefined));
  let answer: (value: unknown) => void = () => {};
  client.mintWebhook.mockReturnValue(
    new Promise((resolve) => {
      answer = resolve;
    })
  );
  const panel = mount();

  fireEvent.click(await screen.findByRole('button', { name: 'New URL' }));
  // The request starts a microtask later, inside the click's operation.
  await waitFor(() =>
    expect(operations).toEqual([
      {
        name: 'routine.webhook.create_url',
        attributes: { 'routine.id': 'routine' },
        runs: 1,
        failed: false,
        outcome: undefined,
      },
    ])
  );
  panel.unmount();
  answer(err([{ code: 'INTERNAL', message: '' }]));
  await waitFor(() => expect(operations[0]?.outcome).toBe('error'));
  expect(operations[0]?.failed).toBe(true);
  expect(requests).toEqual([{ name: 'routine.webhook.create', failed: true }]);

  mount();
  fireEvent.click(await screen.findByRole('button', { name: 'Delete URL' }));
  await waitFor(() =>
    expect(operations[1]).toEqual({
      name: 'routine.webhook.delete_url',
      attributes: { 'routine.id': 'routine' },
      runs: 1,
      failed: false,
      outcome: 'success',
    })
  );
  expect(requests[1]).toEqual({
    name: 'routine.webhook.delete',
    failed: false,
  });
});

it('marks a URL change failed when its request rejects instead of answering', async () => {
  client.getWebhook.mockResolvedValue(ok({ webhook: WEBHOOK }));
  client.mintWebhook.mockRejectedValue(new Error('token refresh failed'));
  mount();

  fireEvent.click(await screen.findByRole('button', { name: 'New URL' }));
  await waitFor(() => expect(operations[0]?.outcome).toBe('error'));
  expect(operations[0]?.failed).toBe(true);
  expect(requests).toEqual([{ name: 'routine.webhook.create', failed: true }]);
  expect(await screen.findByRole('alert')).toBeTruthy();
});

it('marks a URL change failed when its request rejects with no error at all', async () => {
  client.getWebhook.mockResolvedValue(ok({ webhook: WEBHOOK }));
  client.mintWebhook.mockRejectedValue(undefined);
  mount();

  fireEvent.click(await screen.findByRole('button', { name: 'New URL' }));
  await waitFor(() => expect(operations[0]?.outcome).toBe('error'));
  expect(operations[0]?.failed).toBe(true);
  expect(requests).toEqual([{ name: 'routine.webhook.create', failed: true }]);
});

it('sends a URL change made offline at once, so its operation finishes', async () => {
  client.getWebhook.mockResolvedValue(ok({ webhook: WEBHOOK }));
  client.mintWebhook.mockResolvedValue(err([{ code: 'NETWORK', message: '' }]));
  mount();
  const button = await screen.findByRole('button', { name: 'New URL' });
  onlineManager.setOnline(false);

  fireEvent.click(button);
  await waitFor(() => expect(operations[0]?.outcome).toBe('error'));
  expect(client.mintWebhook).toHaveBeenCalledOnce();
  expect(operations[0]?.failed).toBe(true);
  expect(screen.getByRole('alert')).toBeTruthy();
});
