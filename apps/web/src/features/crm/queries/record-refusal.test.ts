import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import type { storageServiceClient } from '@service-storage/client';
import { QueryClient } from '@tanstack/solid-query';
import { err } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { useCompanyQuery } from './companies';
import { useContactQuery } from './contacts';

const client = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});
const disposers: (() => void)[] = [];
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  client.clear();
});

function refusedWith(code: BaseFetchErrorCode) {
  const onReadRefused = vi.fn(async () => {});
  const refuse = async () => err([{ code, message: code }]);
  const refusing: Partial<typeof storageServiceClient> = {
    getCompany: refuse,
    getContact: refuse,
  };
  const storage = new Proxy(refusing, {
    get(target, prop, receiver) {
      if (Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
      throw new Error(`Unexpected storage access: ${String(prop)}`);
    },
  }) as typeof storageServiceClient;
  return { deps: { storage, client, onReadRefused }, onReadRefused };
}

it.each(['UNAUTHORIZED', 'FORBIDDEN'] as const)(
  'asks for the CRM access answer again when a record read is refused with %s',
  async (code) => {
    const { deps, onReadRefused } = refusedWith(code);
    const { company, contact } = createRoot((dispose) => {
      disposers.push(dispose);
      return {
        company: useCompanyQuery(deps, () => 'company-1'),
        contact: useContactQuery(deps, () => 'contact-1'),
      };
    });
    await vi.waitFor(() => expect(company.query.isError).toBe(true));
    await vi.waitFor(() => expect(contact.isError).toBe(true));
    expect(onReadRefused).toHaveBeenCalledTimes(2);
  }
);

it('keeps a refused record loading until access is read again', async () => {
  const { deps, onReadRefused } = refusedWith('UNAUTHORIZED');
  let accessRead = () => {};
  onReadRefused.mockImplementation(
    () =>
      new Promise<void>((resolve) => {
        accessRead = resolve;
      })
  );
  const company = createRoot((dispose) => {
    disposers.push(dispose);
    return useCompanyQuery(deps, () => 'company-1');
  });
  await vi.waitFor(() => expect(onReadRefused).toHaveBeenCalledOnce());
  expect(company.query.isError).toBe(false);
  expect(company.query.isLoading).toBe(true);
  accessRead();
  await vi.waitFor(() => expect(company.query.isError).toBe(true));
});

it.each(['NOT_FOUND', 'GONE', 'SERVER_ERROR', 'NETWORK_ERROR'] as const)(
  'leaves the access answer alone when a record read fails with %s',
  async (code) => {
    const { deps, onReadRefused } = refusedWith(code);
    const { company } = createRoot((dispose) => {
      disposers.push(dispose);
      return { company: useCompanyQuery(deps, () => 'company-1') };
    });
    await vi.waitFor(() => expect(company.query.isError).toBe(true));
    expect(onReadRefused).not.toHaveBeenCalled();
  }
);
