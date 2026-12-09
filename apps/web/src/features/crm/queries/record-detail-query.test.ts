import type { storageServiceClient } from '@service-storage/client';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactDetailResponse } from '@service-storage/generated/schemas/crmContactDetailResponse';
import { QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useCompanyQuery } from './companies';
import { useContactQuery, withReadyGate } from './contacts';
import type { CrmRecordDependencies } from './dependencies';

const COMPANY_RESPONSE: CrmCompanyResponse = {
  id: 'company-1',
  teamId: 'team-1',
  name: 'Example Co',
  hidden: false,
  emailSync: true,
  domains: [
    {
      id: 'domain-1',
      companyId: 'company-1',
      domain: 'example.test',
      createdAt: '2026-12-08T12:00:00Z',
    },
  ],
  createdAt: '2026-12-08T12:00:00Z',
  updatedAt: '2026-12-08T12:00:00Z',
  contacts: [],
};

const CONTACT_RESPONSE: CrmContactDetailResponse = {
  id: 'contact-1',
  companyId: 'company-1',
  name: 'Example Contact',
  email: 'contact@example.test',
  hidden: false,
  createdAt: '2026-12-08T12:00:00Z',
  updatedAt: '2026-12-08T12:00:00Z',
  firstInteraction: '2026-12-08T12:00:00Z',
  lastInteraction: '2026-12-08T12:00:00Z',
};

let client: QueryClient;
const disposers: (() => void)[] = [];

beforeEach(() => {
  client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
});

afterEach(() => {
  for (const dispose of disposers) dispose();
  disposers.length = 0;
  client.clear();
});

function createDeps(
  overrides: Partial<
    Pick<typeof storageServiceClient, 'getCompany' | 'getContact'>
  >
): CrmRecordDependencies {
  const storage = new Proxy<Partial<typeof storageServiceClient>>(overrides, {
    get(target, prop, receiver) {
      if (Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
      throw new Error(`Unexpected storage access: ${String(prop)}`);
    },
  }) as typeof storageServiceClient;
  return { storage, client };
}

describe('CRM record detail query accessors', () => {
  it('exposes no company on initial error and retains loaded company across background refetch errors', async () => {
    let outcome: 'fail' | 'ok' = 'fail';
    const deps = createDeps({
      getCompany: async () =>
        outcome === 'ok'
          ? ok(COMPANY_RESPONSE)
          : err([{ code: 'UNAUTHORIZED' as const, message: 'Forbidden' }]),
    });

    const source = createRoot((dispose) => {
      disposers.push(dispose);
      return useCompanyQuery(deps, () => COMPANY_RESPONSE.id);
    });

    await vi.waitFor(() => expect(source.query.isError).toBe(true));
    expect(source.company()).toBeUndefined();

    outcome = 'ok';
    await source.query.refetch();
    expect(source.query.isError).toBe(false);
    expect(source.query.isSuccess).toBe(true);
    expect(source.company()?.name).toBe('Example Co');

    outcome = 'fail';
    await source.query.refetch();
    expect(source.query.isError).toBe(true);
    expect(source.query.isSuccess).toBe(false);
    expect(source.company()?.name).toBe('Example Co');
  });

  it('exposes no contact on initial error and retains loaded contact across background refetch errors', async () => {
    let outcome: 'fail' | 'ok' = 'fail';
    const deps = createDeps({
      getContact: async () =>
        outcome === 'ok'
          ? ok(CONTACT_RESPONSE)
          : err([{ code: 'UNAUTHORIZED' as const, message: 'Forbidden' }]),
    });

    const source = createRoot((dispose) => {
      disposers.push(dispose);
      return withReadyGate(useContactQuery(deps, () => CONTACT_RESPONSE.id));
    });

    await vi.waitFor(() => expect(source.isError).toBe(true));
    expect(source.data).toBeUndefined();

    outcome = 'ok';
    await source.refetch();
    expect(source.isError).toBe(false);
    expect(source.isSuccess).toBe(true);
    expect(source.data?.name).toBe('Example Contact');

    outcome = 'fail';
    await source.refetch();
    expect(source.isError).toBe(true);
    expect(source.isSuccess).toBe(false);
    expect(source.data?.name).toBe('Example Contact');
  });
});
