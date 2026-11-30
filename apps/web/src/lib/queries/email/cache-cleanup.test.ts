import { err, ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  deleteRecords: vi.fn(),
  syncFence: vi.fn(async () => {}),
  query: vi.fn(),
  updateThreadLabel: vi.fn(),
  updateThreadState: vi.fn(),
  error: vi.fn(),
  enabled: true,
}));
vi.mock('@service-email/client', () => ({
  emailClient: {
    updateThreadLabel: mocks.updateThreadLabel,
    updateThreadState: mocks.updateThreadState,
  },
}));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { error: mocks.error },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlCacheHost: () =>
    mocks.enabled
      ? {
          deleteRecords: mocks.deleteRecords,
          sync: { fence: mocks.syncFence },
        }
      : undefined,
  getGraphqlSoupClient: () => ({ query: mocks.query }),
}));

import {
  refreshEmailThreadCache,
  updateEmailThreadLabel,
  updateEmailThreadState,
} from './cache-cleanup';

beforeEach(() => {
  vi.resetAllMocks();
  mocks.enabled = true;
});

describe('REST thread cache cleanup', () => {
  const args = { thread_id: 'thread-1', label_id: 'trash', value: true };

  it('rechecks a label-update 404 while preserving the original result', async () => {
    const result = err([{ code: 'NOT_FOUND', message: 'gone' }]);
    mocks.updateThreadLabel.mockResolvedValue(result);
    mocks.query.mockReturnValue({
      toPromise: async () => ({
        data: { user: { emailThread: { id: 'thread-1' } } },
      }),
    });
    expect(await updateEmailThreadLabel(args)).toBe(result);
    expect(mocks.query).toHaveBeenCalledWith(
      expect.anything(),
      expect.objectContaining({ threadId: 'thread-1' }),
      { requestPolicy: 'network-only' }
    );
    // A missing label must not evict a surviving conversation.
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
  });

  it.each(['NETWORK_ERROR', 'FORBIDDEN', 'SERVER_ERROR'])(
    'does not evict on %s',
    async (code) => {
      mocks.updateThreadLabel.mockResolvedValue(
        err([{ code, message: 'failed' }])
      );
      await updateEmailThreadLabel(args);
      expect(mocks.deleteRecords).not.toHaveBeenCalled();
      expect(mocks.query).not.toHaveBeenCalled();
    }
  );

  it('does not evict a successful update', async () => {
    mocks.updateThreadLabel.mockResolvedValue(ok({}));
    await updateEmailThreadLabel(args);
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
  });

  // A background sync page read before the edit must not write the thread's
  // old state back over it, whether the cache applies it while the request is
  // in flight or a run that began meanwhile reads it after.
  it('fences the thread before a REST edit and again once it succeeded', async () => {
    mocks.updateThreadState.mockImplementation(async () => {
      expect(mocks.syncFence).toHaveBeenCalledTimes(1);
      return ok(undefined);
    });
    await updateEmailThreadState({
      thread_id: 'thread-1',
      field: 'trashed',
      value: true,
    });
    expect(mocks.syncFence.mock.calls).toEqual([
      [['GraphqlSoupEmailThread:thread-1']],
      [['GraphqlSoupEmailThread:thread-1']],
    ]);

    mocks.syncFence.mockClear();
    mocks.updateThreadLabel.mockImplementation(async () => {
      expect(mocks.syncFence).toHaveBeenCalledTimes(1);
      return ok({});
    });
    await updateEmailThreadLabel(args);
    expect(mocks.syncFence).toHaveBeenCalledTimes(2);
  });

  it('fences a failed REST edit only before it', async () => {
    mocks.updateThreadState.mockResolvedValue(
      err([{ code: 'SERVER_ERROR', message: 'failed' }])
    );
    await updateEmailThreadState({
      thread_id: 'thread-1',
      field: 'trashed',
      value: true,
    });
    expect(mocks.syncFence).toHaveBeenCalledTimes(1);
  });

  it('returns an edit without waiting for the cache to fence it', async () => {
    const result = ok(undefined);
    mocks.updateThreadState.mockResolvedValue(result);
    mocks.syncFence.mockReturnValue(new Promise(() => {}));
    expect(
      await updateEmailThreadState({
        thread_id: 'thread-1',
        field: 'trashed',
        value: true,
      })
    ).toBe(result);
  });

  it('checks the server after REST discard instead of assuming the thread is empty', async () => {
    mocks.query.mockReturnValue({
      toPromise: async () => ({
        data: { user: { emailThread: { id: 'thread-1' } } },
      }),
    });
    await refreshEmailThreadCache('thread-1');
    expect(mocks.query).toHaveBeenCalledWith(
      expect.anything(),
      {
        threadId: 'thread-1',
        offset: 0,
        limit: expect.any(Number),
      },
      { requestPolicy: 'network-only' }
    );
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
  });

  it('does not turn a successful discard into a failure when refresh is offline', async () => {
    mocks.query.mockReturnValue({
      toPromise: async () => {
        throw new Error('offline');
      },
    });
    await expect(refreshEmailThreadCache('thread-1')).resolves.toBeUndefined();
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
    expect(mocks.error).toHaveBeenCalled();
  });

  it('does not initialize a disabled GraphQL cache', async () => {
    mocks.enabled = false;
    await refreshEmailThreadCache('thread-1');
    expect(mocks.query).not.toHaveBeenCalled();
  });
});
