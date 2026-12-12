import { QueryClient } from '@tanstack/query-core';
import { afterEach, expect, it, vi } from 'vitest';
import {
  type CrmAccessMemory,
  createCrmAccessAuthority,
} from './crm-access-authority';
import type { CrmMemberAccessResponse } from './generated/schemas/crmMemberAccessResponse';

const team = '00000000-0000-4000-8000-000000000001';
const allowed: CrmMemberAccessResponse = { allowed: true, team_id: team };
const denied: CrmMemberAccessResponse = { allowed: false, team_id: team };

let client: QueryClient | undefined;
afterEach(() => client?.clear());

function authority(memory?: CrmAccessMemory) {
  const fetchAccess = vi
    .fn<(signal: AbortSignal) => Promise<CrmMemberAccessResponse>>()
    .mockResolvedValue(allowed);
  const queries = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  client = queries;
  let returnToWindow = () => {};
  return {
    access: createCrmAccessAuthority({
      queryClient: () => queries,
      fetchAccess,
      memory,
      onReturn: (read) => {
        returnToWindow = read;
      },
    }),
    fetchAccess,
    returnToWindow: () => returnToWindow(),
  };
}

function memory(account?: string) {
  let stored = account;
  return {
    allowed: (next: string) => stored === next,
    remember: vi.fn((next: string, allowed: boolean) => {
      stored = allowed ? next : undefined;
    }),
    stored: () => stored,
  };
}

it('is pending until the first answer, then allowed for a member with access', async () => {
  const { access, fetchAccess } = authority();
  expect(access.state()).toBe('pending');
  access.setSession('viewer');
  expect(access.state()).toBe('pending');
  expect(access.provenAllowed()).toBe(false);
  await vi.waitFor(() => expect(access.state()).toBe('allowed'));
  expect(access.allowed()).toBe(true);
  expect(access.provenAllowed()).toBe(true);
  expect(access.account()).toBe('viewer');
  expect(fetchAccess).toHaveBeenCalledOnce();
});

it('reads a denial as denied, and no team as nothing to refuse', async () => {
  const { access, fetchAccess } = authority();
  fetchAccess.mockResolvedValue(denied);
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('denied'));
  expect(access.allowed()).toBe(false);
  expect(access.provenAllowed()).toBe(false);

  fetchAccess.mockResolvedValue({ allowed: false, team_id: null });
  await access.refresh();
  expect(access.state()).toBe('allowed');
});

it('keeps the last answer when a later read fails', async () => {
  const { access, fetchAccess } = authority();
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('allowed'));
  fetchAccess.mockRejectedValue(new TypeError('offline'));
  await expect(access.refresh()).rejects.toThrow('offline');
  expect(access.state()).toBe('allowed');
  expect(access.provenAllowed()).toBe(true);
});

it('reports an error when the first read fails', async () => {
  const { access, fetchAccess } = authority();
  fetchAccess.mockRejectedValue(new TypeError('offline'));
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('error'));
  expect(access.provenAllowed()).toBe(false);
  fetchAccess.mockResolvedValue(allowed);
  await access.refresh();
  expect(access.state()).toBe('allowed');
});

it('reads again for a new login of the same account', async () => {
  const { access, fetchAccess } = authority();
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('allowed'));
  access.setSession('viewer');
  expect(fetchAccess).toHaveBeenCalledOnce();
  fetchAccess.mockResolvedValue(denied);
  access.setSession('viewer', 1);
  await vi.waitFor(() => expect(access.state()).toBe('denied'));
  expect(fetchAccess).toHaveBeenCalledTimes(2);
});

it('never applies an answer for the previous account after a switch', async () => {
  const late = Promise.withResolvers<CrmMemberAccessResponse>();
  const { access, fetchAccess } = authority();
  fetchAccess.mockReturnValueOnce(late.promise).mockResolvedValueOnce(denied);
  access.setSession('viewer');
  access.setSession('someone-else');
  expect(access.account()).toBe('someone-else');
  await vi.waitFor(() => expect(access.state()).toBe('denied'));
  late.resolve(allowed);
  await late.promise;
  await Promise.resolve();
  expect(access.state()).toBe('denied');
  expect(access.provenAllowed()).toBe(false);
});

it('forgets access on sign-out without reading', async () => {
  const { access, fetchAccess } = authority();
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('allowed'));
  access.setSession(undefined);
  expect(access.state()).toBe('pending');
  expect(access.account()).toBeUndefined();
  expect(access.provenAllowed()).toBe(false);
  await access.refresh();
  expect(fetchAccess).toHaveBeenCalledOnce();
});

it('opens CRM at once for the account last allowed, proving it only once read', async () => {
  const remembered = memory('viewer');
  const { access, fetchAccess } = authority(remembered);
  const read = Promise.withResolvers<CrmMemberAccessResponse>();
  fetchAccess.mockReturnValueOnce(read.promise);
  access.setSession('viewer');
  expect(access.state()).toBe('allowed');
  expect(access.provenAllowed()).toBe(false);
  expect(fetchAccess).toHaveBeenCalledOnce();

  read.resolve(allowed);
  await vi.waitFor(() => expect(access.provenAllowed()).toBe(true));
  expect(remembered.remember).toHaveBeenCalledExactlyOnceWith('viewer', true);
});

it('waits for the read for another account, and forgets an account once denied', async () => {
  const remembered = memory('someone-else');
  const { access, fetchAccess } = authority(remembered);
  fetchAccess.mockResolvedValue(denied);
  access.setSession('viewer');
  expect(access.state()).toBe('pending');
  await vi.waitFor(() => expect(access.state()).toBe('denied'));
  expect(remembered.stored()).toBeUndefined();
});

it('reads a malformed answer as an error, not as access', async () => {
  const { access, fetchAccess } = authority();
  fetchAccess.mockResolvedValue({} as CrmMemberAccessResponse);
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('error'));
  expect(access.provenAllowed()).toBe(false);
});

it('reads again as CRM opens only once the last answer is older than half a minute', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  try {
    const { access, fetchAccess } = authority();
    access.setSession('viewer');
    await vi.waitFor(() => expect(access.state()).toBe('allowed'));
    access.recheck();
    expect(fetchAccess).toHaveBeenCalledOnce();

    vi.setSystemTime(Date.now() + 31_000);
    fetchAccess.mockResolvedValue(denied);
    access.recheck();
    await vi.waitFor(() => expect(access.state()).toBe('denied'));
    expect(fetchAccess).toHaveBeenCalledTimes(2);
  } finally {
    vi.useRealTimers();
  }
});

it('reads again on returning to the window, so a revoke and a restore made elsewhere both arrive', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  try {
    const { access, fetchAccess, returnToWindow } = authority();
    returnToWindow();
    expect(fetchAccess).not.toHaveBeenCalled();

    access.setSession('viewer');
    await vi.waitFor(() => expect(access.state()).toBe('allowed'));
    returnToWindow();
    expect(fetchAccess).toHaveBeenCalledOnce();

    vi.setSystemTime(Date.now() + 31_000);
    fetchAccess.mockResolvedValue(denied);
    returnToWindow();
    await vi.waitFor(() => expect(access.state()).toBe('denied'));

    vi.setSystemTime(Date.now() + 31_000);
    fetchAccess.mockResolvedValue(allowed);
    returnToWindow();
    await vi.waitFor(() => expect(access.state()).toBe('allowed'));
    expect(access.provenAllowed()).toBe(true);
    expect(fetchAccess).toHaveBeenCalledTimes(3);
  } finally {
    vi.useRealTimers();
  }
});

it('keeps a remembered answer while reads fail, and closes CRM on a denial', async () => {
  const remembered = memory('viewer');
  const { access, fetchAccess } = authority(remembered);
  fetchAccess.mockRejectedValue(new TypeError('offline'));
  access.setSession('viewer');
  await vi.waitFor(() => expect(fetchAccess).toHaveBeenCalledOnce());
  await expect(access.refresh()).rejects.toThrow('offline');
  expect(access.state()).toBe('allowed');
  expect(access.provenAllowed()).toBe(false);

  fetchAccess.mockResolvedValue(denied);
  await access.refresh();
  expect(access.state()).toBe('denied');
  expect(remembered.stored()).toBeUndefined();
});

it('starts no second read while one is in flight', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  try {
    const { access, fetchAccess } = authority();
    access.setSession('viewer');
    await vi.waitFor(() => expect(access.state()).toBe('allowed'));
    vi.setSystemTime(Date.now() + 31_000);
    const read = Promise.withResolvers<CrmMemberAccessResponse>();
    fetchAccess.mockReturnValueOnce(read.promise);
    access.recheck();
    access.recheck();
    expect(fetchAccess).toHaveBeenCalledTimes(2);
    read.resolve(allowed);
  } finally {
    vi.useRealTimers();
  }
});

it('tells listeners when a read allows the member again after a denial, and only then', async () => {
  const { access, fetchAccess } = authority(memory('viewer'));
  const allowedAgain = vi.fn();
  const stop = access.onAllowedAgain(allowedAgain);
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.provenAllowed()).toBe(true));
  await access.refresh();
  expect(allowedAgain).not.toHaveBeenCalled();

  fetchAccess.mockResolvedValue(denied);
  await access.refresh();
  expect(access.state()).toBe('denied');
  await access.refresh();
  expect(allowedAgain).not.toHaveBeenCalled();

  fetchAccess.mockResolvedValue(allowed);
  await access.refresh();
  expect(allowedAgain).toHaveBeenCalledOnce();
  await access.refresh();
  expect(allowedAgain).toHaveBeenCalledOnce();

  stop();
  fetchAccess.mockResolvedValue(denied);
  await access.refresh();
  fetchAccess.mockResolvedValue(allowed);
  await access.refresh();
  expect(allowedAgain).toHaveBeenCalledOnce();
});

it('reads at once after the server refuses a CRM read, inside the half minute, sharing a read under way', async () => {
  const { access, fetchAccess } = authority();
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('allowed'));
  expect(fetchAccess).toHaveBeenCalledOnce();

  let answer: (access: CrmMemberAccessResponse) => void = () => {};
  fetchAccess.mockImplementation(
    () =>
      new Promise((resolve) => {
        answer = resolve;
      })
  );
  const first = access.readAfterRefusal();
  const second = access.readAfterRefusal();
  expect(fetchAccess).toHaveBeenCalledTimes(2);
  answer(denied);
  await Promise.all([first, second]);
  expect(access.state()).toBe('denied');
});

it('tells listeners once when a denial, then a failed read, then an allowed answer arrive', async () => {
  const { access, fetchAccess } = authority();
  const allowedAgain = vi.fn();
  access.onAllowedAgain(allowedAgain);
  fetchAccess.mockResolvedValue(denied);
  access.setSession('viewer');
  await vi.waitFor(() => expect(access.state()).toBe('denied'));
  fetchAccess.mockRejectedValue(new TypeError('offline'));
  await expect(access.refresh()).rejects.toThrow('offline');
  expect(access.state()).toBe('denied');
  fetchAccess.mockResolvedValue(allowed);
  await access.refresh();
  expect(allowedAgain).toHaveBeenCalledOnce();
});

it('tells no listener when a denied account signs out and an allowed one signs in', async () => {
  const { access, fetchAccess } = authority();
  const allowedAgain = vi.fn();
  access.onAllowedAgain(allowedAgain);
  fetchAccess.mockResolvedValue(denied);
  access.setSession('denied-viewer');
  await vi.waitFor(() => expect(access.state()).toBe('denied'));
  fetchAccess.mockResolvedValue(allowed);
  access.setSession('allowed-viewer');
  await vi.waitFor(() => expect(access.state()).toBe('allowed'));
  expect(allowedAgain).not.toHaveBeenCalled();
});
