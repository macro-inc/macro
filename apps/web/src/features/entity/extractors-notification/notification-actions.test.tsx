import type { NotificationStack } from '@notifications';
import { MutationUndoProvider, useMutationUndoContext } from '@queries/undo';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  done: vi.fn(async (_ids: string[]) => {}),
  undone: vi.fn(async (_ids: string[]) => {}),
  redo: vi.fn(async (_ids: string[]) => {}),
  override: vi.fn((_ids: readonly string[], _done: boolean | undefined) =>
    Object.assign(vi.fn(), { release: vi.fn() })
  ),
  restoreFocus: vi.fn(async (_id?: string) => {}),
  activeSplit: 'split-1',
  toast: {
    success: vi.fn(() => 7),
    dismiss: vi.fn(),
    failure: vi.fn(),
    isNewest: vi.fn(() => true),
  },
}));

vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({ bulkMarkAsRead: vi.fn() }),
}));
vi.mock('@app/features/next-soup/soup-context', () => ({
  useMaybeSoup: () => undefined,
}));
vi.mock('@app/features/next-soup/utils', () => ({
  restoreSoupFocus: mocks.restoreFocus,
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({ activeSplitId: () => mocks.activeSplit }),
}));
vi.mock('@core/component/Toast/Toast', () => ({ toast: mocks.toast }));
vi.mock(
  '@icon/system/regular/arrow-counter-clockwise.svg?component-solid',
  () => ({ default: () => null })
);
vi.mock('@notifications', () => ({
  executeMarkNotificationsDone: mocks.redo,
  executeMarkNotificationsUndone: mocks.undone,
  getAllNotificationsFromGroup: () => [{ id: 'n1' }, { id: 'n2' }],
  setDoneOverride: mocks.override,
}));
vi.mock('@queries/notification/user-notifications', () => ({
  bulkMarkNotificationsAsDone: mocks.done,
}));

import { useNotificationStackActions } from './notification-actions';

const cleanup: (() => void)[] = [];

function mount() {
  const client = new QueryClient({
    defaultOptions: { mutations: { retry: false } },
  });
  let actions!: ReturnType<typeof useNotificationStackActions>;
  let undo!: ReturnType<typeof useMutationUndoContext>;
  createRoot((dispose) => {
    cleanup.push(() => {
      dispose();
      client.clear();
    });
    const Capture = () => {
      undo = useMutationUndoContext();
      actions = useNotificationStackActions({
        stack: {} as NotificationStack,
        entityId: 'channel-1',
      });
      return null;
    };
    return (
      <QueryClientProvider client={client}>
        <MutationUndoProvider>
          <Capture />
        </MutationUndoProvider>
      </QueryClientProvider>
    );
  });
  return { actions, undo, client };
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.activeSplit = 'split-1';
});
afterEach(() => {
  for (const dispose of cleanup.splice(0)) dispose();
});

describe('useNotificationStackActions', () => {
  it('announces a stack done before the write lands', async () => {
    let land!: () => void;
    mocks.done.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        land = resolve;
      })
    );
    const { actions, undo, client } = mount();

    actions.markStackAsDone();
    await vi.waitFor(() => expect(undo.canUndo()).toBe(true));
    expect(mocks.override).toHaveBeenCalledExactlyOnceWith(['n1', 'n2'], true);
    expect(mocks.toast.success).toHaveBeenCalledExactlyOnceWith(
      'Marked as done',
      expect.objectContaining({ duration: 3_000 })
    );
    expect(mocks.toast.success.mock.calls[0]).toHaveProperty(
      '1.hideOnMobile',
      true
    );
    expect(mocks.done).toHaveBeenCalledWith(['n1', 'n2']);

    land();
    await vi.waitFor(() => expect(client.isMutating()).toBe(0));
    expect(mocks.toast.success).toHaveBeenCalledOnce();
  });

  it('takes the notice down on an early Undo and reverses the done once it lands', async () => {
    let land!: () => void;
    mocks.done.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        land = resolve;
      })
    );
    const { actions, undo } = mount();
    actions.markStackAsDone();
    await vi.waitFor(() => expect(undo.canUndo()).toBe(true));

    const reversal = undo.undo();
    expect(mocks.toast.dismiss).toHaveBeenCalledWith(7);
    expect(mocks.undone).not.toHaveBeenCalled();
    // The stack is still hidden, so there is nothing to focus yet.
    expect(mocks.restoreFocus).not.toHaveBeenCalled();

    land();
    await reversal;
    expect(mocks.undone).toHaveBeenCalledExactlyOnceWith(['n1', 'n2']);
    expect(mocks.restoreFocus).toHaveBeenCalledExactlyOnceWith('channel-1');
    expect(mocks.override.mock.results[0].value).not.toHaveBeenCalled();
    expect(undo.canRedo()).toBe(true);
  });

  it('leaves focus alone when another split took it while the done was pending', async () => {
    let land!: () => void;
    mocks.done.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        land = resolve;
      })
    );
    const { actions, undo } = mount();
    actions.markStackAsDone();
    await vi.waitFor(() => expect(undo.canUndo()).toBe(true));

    const reversal = undo.undo();
    mocks.activeSplit = 'split-2';
    land();
    await reversal;
    expect(mocks.undone).toHaveBeenCalledExactlyOnceWith(['n1', 'n2']);
    expect(mocks.restoreFocus).not.toHaveBeenCalled();
  });

  it.each([false, true])(
    'takes back the notice and Undo of a failed done (undo=%s)',
    async (requestUndo) => {
      let fail!: (error: Error) => void;
      mocks.done.mockReturnValueOnce(
        new Promise<void>((_resolve, reject) => {
          fail = reject;
        })
      );
      const { actions, undo } = mount();
      actions.markStackAsDone();
      await vi.waitFor(() => expect(undo.canUndo()).toBe(true));
      const reversal = requestUndo ? undo.undo() : Promise.resolve();

      fail(new Error('offline'));
      await reversal;
      await vi.waitFor(() =>
        expect(mocks.toast.failure).toHaveBeenCalledExactlyOnceWith(
          'Failed to mark as done'
        )
      );
      expect(mocks.toast.dismiss).toHaveBeenCalledWith(7);
      expect(mocks.override.mock.results[0].value).toHaveBeenCalledOnce();
      expect(mocks.undone).not.toHaveBeenCalled();
      expect(undo.canUndo()).toBe(false);
      expect(undo.canRedo()).toBe(false);
    }
  );

  it('announces a redo before its write lands; its Undo waits for the redo', async () => {
    const { actions, undo, client } = mount();
    actions.markStackAsDone();
    await vi.waitFor(() => expect(client.isMutating()).toBe(0));
    await undo.undo();
    mocks.undone.mockClear();

    let land!: () => void;
    mocks.redo.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        land = resolve;
      })
    );
    const redone = undo.redo();
    expect(mocks.redo).toHaveBeenCalledExactlyOnceWith(['n1', 'n2']);
    expect(mocks.toast.success).toHaveBeenCalledTimes(2);
    expect(undo.canUndo()).toBe(true);

    const reversal = undo.undo();
    expect(mocks.toast.dismiss).toHaveBeenCalledTimes(2);
    expect(mocks.undone).not.toHaveBeenCalled();

    land();
    await redone;
    await reversal;
    expect(mocks.undone).toHaveBeenCalledExactlyOnceWith(['n1', 'n2']);
    expect(undo.canRedo()).toBe(true);
  });

  it('takes the notice of a failed redo back and keeps the redo to try again', async () => {
    const { actions, undo, client } = mount();
    actions.markStackAsDone();
    await vi.waitFor(() => expect(client.isMutating()).toBe(0));
    await undo.undo();

    let fail!: (error: Error) => void;
    mocks.redo.mockReturnValueOnce(
      new Promise<void>((_resolve, reject) => {
        fail = reject;
      })
    );
    const onError = vi.fn();
    const redone = undo.redo({ onError });
    expect(mocks.toast.success).toHaveBeenCalledTimes(2);

    fail(new Error('rejected'));
    await redone;
    expect(onError).toHaveBeenCalledOnce();
    expect(mocks.toast.dismiss).toHaveBeenCalledTimes(2);
    expect(undo.canUndo()).toBe(false);
    expect(undo.canRedo()).toBe(true);
  });
});
