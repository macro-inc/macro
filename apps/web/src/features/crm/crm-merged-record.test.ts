import { createContext, createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';

const router = vi.hoisted(() => ({
  holder: undefined as
    | { pane?: string; activate: () => void; claim: string }
    | undefined,
  calls: [] as string[],
}));

const fakeRouter = {
  claims: { holderOf: () => router.holder },
  updateSearch: vi.fn((pane: string, namespace: string) => {
    router.calls.push(`search ${pane} ${namespace}`);
  }),
  canGo: () => true,
  navigatePane: vi.fn(async (pane: string, delta: number) => {
    router.calls.push(`navigate ${pane} ${delta}`);
  }),
  close: vi.fn(),
};

vi.mock('@app/lib/split-router/solid/context', () => ({
  PaneContext: createContext({ pane: () => 'pane-a' }),
  useOptionalSplitRouter: () => fakeRouter,
}));
vi.mock('./crm-route', () => ({
  crmRecordClaim: (record: { recordType: string; recordId: string }) => ({
    namespace: 'crm-record-claim',
    id: `${record.recordType}:${record.recordId}`,
  }),
  crmRecordSearch: { namespace: 'crm-record' },
  crmRecordSearchCodec: { serialize: (value: unknown) => value },
}));

const { useOpenMergedRecord } = await import('./crm-merged-record');

afterEach(() => {
  router.holder = undefined;
  router.calls = [];
  vi.clearAllMocks();
});

const survivor = { type: 'contact', id: 'stay-1' } as const;

function openMergedWith(commentId: string | undefined) {
  const open = vi.fn();
  const openMerged = createRoot(() =>
    useOpenMergedRecord(open, () => commentId)
  );
  openMerged(survivor);
  return open;
}

describe('useOpenMergedRecord', () => {
  it('brings up the split already showing the record that stays at the linked message', async () => {
    const activate = vi.fn(() => router.calls.push('activate'));
    router.holder = { pane: 'pane-b', activate, claim: 'contact:stay-1' };

    const open = openMergedWith('message-1');
    await vi.waitFor(() => expect(activate).toHaveBeenCalled());

    expect(open).not.toHaveBeenCalled();
    expect(fakeRouter.updateSearch).toHaveBeenCalledExactlyOnceWith(
      'pane-b',
      'crm-record',
      { commentId: 'message-1', seek: expect.any(String) },
      { history: 'replace' }
    );
    expect(router.calls).toEqual([
      'search pane-b crm-record',
      'navigate pane-a -1',
      'activate',
    ]);
  });

  it('brings up that split as it is when no message was linked', async () => {
    const activate = vi.fn();
    router.holder = { pane: 'pane-b', activate, claim: 'contact:stay-1' };

    openMergedWith(undefined);
    await vi.waitFor(() => expect(activate).toHaveBeenCalled());

    expect(fakeRouter.updateSearch).not.toHaveBeenCalled();
  });

  it('shows the record that stays in place when no other split shows it', () => {
    const open = openMergedWith('message-1');

    expect(open).toHaveBeenCalledExactlyOnceWith(survivor);
    expect(fakeRouter.updateSearch).not.toHaveBeenCalled();
  });
});
