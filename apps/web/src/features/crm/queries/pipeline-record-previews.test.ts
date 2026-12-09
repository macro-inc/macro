import { QueryClient } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';

const graphqlEdits = vi.hoisted(() => ({
  rename: vi.fn(),
  domain: vi.fn(),
}));
vi.mock('@service-storage/graphql-crm-edits', () => ({
  renameGraphqlCrmCompany: graphqlEdits.rename,
  editGraphqlCrmCompanyDomain: graphqlEdits.domain,
}));
vi.mock('@service-storage/crm-contacts', () => ({
  invalidateCachedCrmContacts: vi.fn(async () => undefined),
}));

import {
  useEditCompanyDomainMutation,
  useSetCompanyNameMutation,
} from './companies';
import { useSetContactNameMutation } from './contacts';
import type {
  CrmCreateDependencies,
  CrmRecordDependencies,
} from './dependencies';
import { crmKeys } from './keys';
import { createPipelineRecordPreviewBatcher } from './pipeline-record-previews';

const TRACKED = '0190a000-0000-7000-8000-000000000001';
const UNTRACKED = '0190a000-0000-7000-8000-000000000002';
const OTHER = '0190a000-0000-7000-8000-000000000003';

afterEach(() => vi.useRealTimers());

it('asks each pipeline once for the records its chips name', async () => {
  vi.useFakeTimers();
  const fetch = vi.fn(async (pipelineId: string, recordIds: string[]) =>
    pipelineId === 'deals'
      ? new Map([
          [
            TRACKED,
            { id: TRACKED, name: 'Tracked Co', detail: 'tracked.example.com' },
          ],
        ])
      : new Map(recordIds.map((id) => [id, { id, name: 'Pat Example' }]))
  );
  const load = createPipelineRecordPreviewBatcher(fetch);
  const results = Promise.all([
    load('deals', TRACKED),
    load('deals', UNTRACKED),
    load('deals', TRACKED.toUpperCase()),
    load('people', OTHER),
  ]);
  await vi.advanceTimersByTimeAsync(35);

  expect(fetch).toHaveBeenCalledTimes(2);
  expect(fetch).toHaveBeenCalledWith('deals', [
    TRACKED,
    UNTRACKED,
    TRACKED.toUpperCase(),
  ]);
  expect(fetch).toHaveBeenCalledWith('people', [OTHER]);
  expect(await results).toEqual([
    { id: TRACKED, name: 'Tracked Co', detail: 'tracked.example.com' },
    null,
    { id: TRACKED, name: 'Tracked Co', detail: 'tracked.example.com' },
    { id: OTHER, name: 'Pat Example' },
  ]);
});

it('fails only the records of a pipeline whose request failed', async () => {
  vi.useFakeTimers();
  const load = createPipelineRecordPreviewBatcher(async (pipelineId) => {
    if (pipelineId === 'unshared') throw new Error('unauthorized');
    return new Map([[TRACKED, { id: TRACKED, name: 'Tracked Co' }]]);
  });
  const failed = expect(load('unshared', TRACKED)).rejects.toThrow(
    'unauthorized'
  );
  const named = load('deals', TRACKED);
  await vi.advanceTimersByTimeAsync(35);
  await failed;
  expect(await named).toEqual({ id: TRACKED, name: 'Tracked Co' });
});

it('renaming a contact invalidates open pipeline rows and that contact preview without touching pipeline schemas or catalogs', async () => {
  const client = new QueryClient({
    defaultOptions: {
      queries: { staleTime: Infinity },
      mutations: { retry: false },
    },
  });
  const pipelineRows = [
    'crm',
    'pipeline',
    'deals',
    'database-editor',
    'table-1',
    'rows',
    { filter: null, sort: [{ column: 'col-1', direction: 'ascending' }] },
  ] as const;
  const pipelineSchema = [
    'crm',
    'pipeline',
    'deals',
    'database-editor',
    'table-1',
    'schema',
  ] as const;
  const ownPreview = crmKeys.pipelineRecordPreview(
    'deals',
    TRACKED.toUpperCase()
  ).queryKey;
  const otherPreview = crmKeys.pipelineRecordPreview('deals', OTHER).queryKey;
  const pipelineCatalog = crmKeys.pipelines('team-1').queryKey;

  client.setQueryData(pipelineRows, { rows: [], version: 1 });
  client.setQueryData(pipelineSchema, { id: 'table-1' });
  client.setQueryData(ownPreview, { id: TRACKED, name: 'Before' });
  client.setQueryData(otherPreview, { id: OTHER, name: 'Other' });
  client.setQueryData(pipelineCatalog, ['deals']);

  type Storage = CrmRecordDependencies['storage'];
  const setContactName: Storage['setContactName'] = async () => ok(undefined);
  const storage: Partial<Storage> = { setContactName };
  const deps: CrmRecordDependencies = { client, storage: storage as Storage };
  const { rename, dispose } = createRoot((dispose) => ({
    rename: useSetContactNameMutation(deps),
    dispose,
  }));

  await rename.mutateAsync({ contactId: TRACKED, name: 'After' });

  expect(client.getQueryState(pipelineRows)?.isInvalidated).toBe(true);
  expect(client.getQueryState(ownPreview)?.isInvalidated).toBe(true);
  expect(client.getQueryState(pipelineSchema)?.isInvalidated).toBe(false);
  expect(client.getQueryState(otherPreview)?.isInvalidated).toBe(false);
  expect(client.getQueryState(pipelineCatalog)?.isInvalidated).toBe(false);
  dispose();
  client.clear();
});

it.each(['rename', 'domain'] as const)(
  'company %s invalidates open pipeline rows and that company preview without touching pipeline schemas or catalogs',
  async (operation) => {
    const client = new QueryClient({
      defaultOptions: {
        queries: { staleTime: Infinity },
        mutations: { retry: false },
      },
    });
    const pipelineRows = [
      'crm',
      'pipeline',
      'deals',
      'database-editor',
      'table-1',
      'rows',
      { filter: null, sort: [{ column: 'col-1', direction: 'ascending' }] },
    ] as const;
    const unsortedRows = [
      'crm',
      'pipeline',
      'deals',
      'database-editor',
      'table-1',
      'rows',
      { filter: null, sort: [] },
    ] as const;
    const pipelineSchema = [
      'crm',
      'pipeline',
      'deals',
      'database-editor',
      'table-1',
      'schema',
    ] as const;
    const ownPreview = crmKeys.pipelineRecordPreview('deals', TRACKED).queryKey;
    const otherPreview = crmKeys.pipelineRecordPreview('deals', OTHER).queryKey;
    const pipelineCatalog = crmKeys.pipelines('team-1').queryKey;

    client.setQueryData(pipelineRows, { rows: [], version: 1 });
    client.setQueryData(unsortedRows, { rows: [], version: 1 });
    client.setQueryData(pipelineSchema, { id: 'table-1' });
    client.setQueryData(ownPreview, { id: TRACKED, name: 'Before' });
    client.setQueryData(otherPreview, { id: OTHER, name: 'Other' });
    client.setQueryData(pipelineCatalog, ['deals']);

    graphqlEdits.rename.mockResolvedValue({
      id: TRACKED,
      queued: false,
      effectsResolved: true,
      listsReadAgain: true,
    });
    graphqlEdits.domain.mockResolvedValue({
      id: TRACKED,
      queued: false,
      effectsResolved: true,
      listsReadAgain: true,
      payload: { companyId: TRACKED, domains: [] },
    });

    type Storage = CrmCreateDependencies['storage'];
    const storage: Partial<Storage> = {};
    const deps: CrmCreateDependencies = {
      client,
      storage: storage as Storage,
      hasLiveCache: () => true,
    };
    const { rename, domain, dispose } = createRoot((dispose) => ({
      rename: useSetCompanyNameMutation(deps),
      domain: useEditCompanyDomainMutation(deps),
      dispose,
    }));

    if (operation === 'rename') {
      await rename.mutateAsync({ companyId: TRACKED, name: 'After' });
    } else {
      await domain.mutateAsync({
        companyId: TRACKED,
        domain: 'after.example.com',
        change: 'add',
      });
    }

    expect(client.getQueryState(pipelineRows)?.isInvalidated).toBe(true);
    expect(client.getQueryState(unsortedRows)?.isInvalidated).toBe(false);
    expect(client.getQueryState(ownPreview)?.isInvalidated).toBe(true);
    expect(client.getQueryState(pipelineSchema)?.isInvalidated).toBe(false);
    expect(client.getQueryState(otherPreview)?.isInvalidated).toBe(false);
    expect(client.getQueryState(pipelineCatalog)?.isInvalidated).toBe(false);
    dispose();
    client.clear();
  }
);
