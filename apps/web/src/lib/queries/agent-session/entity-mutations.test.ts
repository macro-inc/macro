import { errAsync, okAsync } from 'neverthrow';
import { beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  deleteSession: vi.fn(),
  getSession: vi.fn(),
  deleteRecords: vi.fn(),
}));
vi.mock('@service-agent-harness/client', () => ({
  agentHarnessServiceClient: {
    delete: mocks.deleteSession,
    get: mocks.getSession,
  },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getEntityGraphqlClient: () => ({ mutation: vi.fn() }),
  getGraphqlCacheHost: () => ({
    disabled: false,
    deleteRecords: mocks.deleteRecords,
  }),
}));

import type { OnSoupDeletion } from '../storage/entity-mutations';
import { deleteAgentSession } from './entity-mutations';

const SESSION = '01a266f2-9dbf-7445-b852-6f53fe1892c2';

function receipts() {
  const acknowledged: Promise<boolean>[] = [];
  const onDeletion: OnSoupDeletion = {
    onDispatched: () => {},
    onAcknowledged: (receipt) => acknowledged.push(receipt),
  };
  return { acknowledged, onDeletion };
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.deleteRecords.mockResolvedValue(undefined);
});

it('drops the deleted session from this device cache once the server confirms', async () => {
  mocks.deleteSession.mockReturnValue(okAsync(undefined));
  const { acknowledged, onDeletion } = receipts();

  await deleteAgentSession(SESSION, onDeletion);

  expect(mocks.deleteRecords).toHaveBeenCalledWith([
    `GraphqlSoupAgentSession:${SESSION}`,
  ]);
  expect(await Promise.all(acknowledged)).toEqual([true]);
});

it('keeps a session this account can still read when the server refuses the delete', async () => {
  mocks.deleteSession.mockReturnValue(
    errAsync([{ code: 'FORBIDDEN', message: 'not the owner' }])
  );
  mocks.getSession.mockReturnValue(okAsync({ id: SESSION }));
  const { acknowledged, onDeletion } = receipts();

  await expect(deleteAgentSession(SESSION, onDeletion)).rejects.toThrow();

  expect(mocks.deleteRecords).not.toHaveBeenCalled();
  expect(acknowledged).toEqual([]);
});

it('drops a session the server no longer has when deleting it again', async () => {
  mocks.deleteSession.mockReturnValue(
    errAsync([{ code: 'FORBIDDEN', message: 'no access' }])
  );
  mocks.getSession.mockReturnValue(
    errAsync([{ code: 'NOT_FOUND', message: 'no such session' }])
  );
  const { acknowledged, onDeletion } = receipts();

  await deleteAgentSession(SESSION, onDeletion);

  expect(mocks.deleteRecords).toHaveBeenCalledWith([
    `GraphqlSoupAgentSession:${SESSION}`,
  ]);
  expect(await Promise.all(acknowledged)).toEqual([true]);
});

it('keeps the cached session when the sign-in has lapsed', async () => {
  mocks.deleteSession.mockReturnValue(
    errAsync([{ code: 'UNAUTHORIZED', message: 'session expired' }])
  );
  mocks.getSession.mockReturnValue(
    errAsync([{ code: 'UNAUTHORIZED', message: 'session expired' }])
  );
  const { acknowledged, onDeletion } = receipts();

  await expect(deleteAgentSession(SESSION, onDeletion)).rejects.toThrow();

  expect(mocks.deleteRecords).not.toHaveBeenCalled();
  expect(acknowledged).toEqual([]);
});

it('keeps the cached session when the delete fails for another reason', async () => {
  mocks.deleteSession.mockReturnValue(
    errAsync([{ code: 'INTERNAL_SERVER_ERROR', message: 'unavailable' }])
  );
  const { acknowledged, onDeletion } = receipts();

  await expect(deleteAgentSession(SESSION, onDeletion)).rejects.toThrow();

  expect(mocks.getSession).not.toHaveBeenCalled();
  expect(mocks.deleteRecords).not.toHaveBeenCalled();
  expect(acknowledged).toEqual([]);
});

it('reports a cache that could not drop the session as unacknowledged', async () => {
  mocks.deleteSession.mockReturnValue(okAsync(undefined));
  mocks.deleteRecords.mockRejectedValue(new Error('cache closed'));
  const { acknowledged, onDeletion } = receipts();

  await deleteAgentSession(SESSION, onDeletion);

  expect(await Promise.all(acknowledged)).toEqual([false]);
});
