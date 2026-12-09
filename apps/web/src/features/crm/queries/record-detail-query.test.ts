import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import type { storageServiceClient } from '@service-storage/client';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactDetailResponse } from '@service-storage/generated/schemas/crmContactDetailResponse';
import { QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useCompanyQuery } from './companies';
import { useContactQuery } from './contacts';
import type { CrmRecordDependencies } from './dependencies';
import { withReadyGate } from './record-ready-gate';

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

const TRANSIENT_CODES: readonly BaseFetchErrorCode[] = [
  'NETWORK_ERROR',
  'SERVER_ERROR',
  'HTTP_ERROR',
];

const UNAVAILABLE_CODES: readonly BaseFetchErrorCode[] = [
  'NOT_FOUND',
  'FORBIDDEN',
  'UNAUTHORIZED',
  'GONE',
];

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
  it('retains a loaded company on transient refetch errors and drops it on not-found/forbidden refetch errors', async () => {
    let outcome: 'ok' | BaseFetchErrorCode = 'NOT_FOUND';
    const deps = createDeps({
      getCompany: async () =>
        outcome === 'ok'
          ? ok(COMPANY_RESPONSE)
          : err([{ code: outcome, message: outcome }]),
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

    for (const code of TRANSIENT_CODES) {
      outcome = code;
      await source.query.refetch();
      expect(source.query.isError).toBe(true);
      expect(source.query.isSuccess).toBe(false);
      expect(source.company()?.name).toBe('Example Co');
    }

    for (const code of UNAVAILABLE_CODES) {
      outcome = 'ok';
      await source.query.refetch();
      expect(source.company()?.name).toBe('Example Co');

      outcome = code;
      await source.query.refetch();
      expect(source.query.isError).toBe(true);
      expect(source.query.isSuccess).toBe(false);
      expect(source.company()).toBeUndefined();
    }

    // After an access/not-found rejection, a subsequent transient retry error
    // must keep the rejected snapshot hidden until a read succeeds.
    outcome = 'ok';
    await source.query.refetch();
    expect(source.company()?.name).toBe('Example Co');

    outcome = 'NOT_FOUND';
    await source.query.refetch();
    expect(source.query.isError).toBe(true);
    expect(source.company()).toBeUndefined();

    outcome = 'SERVER_ERROR';
    await source.query.refetch();
    expect(source.query.isError).toBe(true);
    expect(source.company()).toBeUndefined();

    outcome = 'NETWORK_ERROR';
    await source.query.refetch();
    expect(source.query.isError).toBe(true);
    expect(source.company()).toBeUndefined();

    // Recovering after a rejected snapshot shows the company again, and a
    // later transient error after recovery keeps the freshly read company.
    outcome = 'ok';
    await source.query.refetch();
    expect(source.query.isError).toBe(false);
    expect(source.company()?.name).toBe('Example Co');

    outcome = 'SERVER_ERROR';
    await source.query.refetch();
    expect(source.query.isError).toBe(true);
    expect(source.company()?.name).toBe('Example Co');
  });

  it('retains a loaded contact on transient refetch errors and drops it on not-found/forbidden refetch errors', async () => {
    let outcome: 'ok' | BaseFetchErrorCode = 'NOT_FOUND';
    const deps = createDeps({
      getContact: async () =>
        outcome === 'ok'
          ? ok(CONTACT_RESPONSE)
          : err([{ code: outcome, message: outcome }]),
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

    for (const code of TRANSIENT_CODES) {
      outcome = code;
      await source.refetch();
      expect(source.isError).toBe(true);
      expect(source.isSuccess).toBe(false);
      expect(source.data?.name).toBe('Example Contact');
    }

    for (const code of UNAVAILABLE_CODES) {
      outcome = 'ok';
      await source.refetch();
      expect(source.data?.name).toBe('Example Contact');

      outcome = code;
      await source.refetch();
      expect(source.isError).toBe(true);
      expect(source.isSuccess).toBe(false);
      expect(source.data).toBeUndefined();
    }

    // After an access/not-found rejection, a subsequent transient retry error
    // must keep the rejected snapshot hidden until a read succeeds.
    outcome = 'ok';
    await source.refetch();
    expect(source.data?.name).toBe('Example Contact');

    outcome = 'NOT_FOUND';
    await source.refetch();
    expect(source.isError).toBe(true);
    expect(source.data).toBeUndefined();

    outcome = 'SERVER_ERROR';
    await source.refetch();
    expect(source.isError).toBe(true);
    expect(source.data).toBeUndefined();

    outcome = 'NETWORK_ERROR';
    await source.refetch();
    expect(source.isError).toBe(true);
    expect(source.data).toBeUndefined();

    // Recovering after a rejected snapshot shows the contact again, and a
    // later transient error after recovery keeps the freshly read contact.
    outcome = 'ok';
    await source.refetch();
    expect(source.isError).toBe(false);
    expect(source.data?.name).toBe('Example Contact');

    outcome = 'SERVER_ERROR';
    await source.refetch();
    expect(source.isError).toBe(true);
    expect(source.data?.name).toBe('Example Contact');
  });
});
