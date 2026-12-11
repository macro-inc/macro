import { ThrownResultError } from '@core/util/result';
import { QueryClient, QueryObserver } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import { crmKeys } from './keys';
import {
  createMailboxRemovalSource,
  type RemovalEffects,
} from './mailbox-removal';
import { CRM_TEAM_SETTINGS_QUERY_KEY } from './team-config';

const effects = {
  remove: vi.fn<RemovalEffects['remove']>(),
  delete: vi.fn<RemovalEffects['delete']>(),
  restore: vi.fn<RemovalEffects['restore']>(),
  forget: vi.fn<RemovalEffects['forgetRemoved']>(async () => {}),
  contacts: vi.fn<RemovalEffects['invalidateContacts']>(async () => {}),
  refresh: vi.fn<RemovalEffects['refreshLists']>(async () => {}),
};

const MAILBOX = {
  linkId: 'link-1',
  email: 'sam@acme.example',
  userId: 'macro|sam@acme.example',
  sharing: false,
  isSharedInbox: false,
};
const PREVIEW = {
  mailbox: MAILBOX,
  companies: 2,
  contacts: 3,
  archivedCompanies: 0,
  revision: 'r1',
};
const SAVED = { __typename: 'GraphqlMutationSuccess' as const, effects: [] };

let client: QueryClient;
beforeEach(() => {
  vi.clearAllMocks();
  client = new QueryClient();
});

function source(removals: Record<string, unknown> = {}) {
  return createMailboxRemovalSource(
    {
      client,
      hasLiveCache: () => false,
      removals: removals as never,
      effects: {
        remove: effects.remove,
        delete: effects.delete,
        restore: effects.restore,
        forgetRemoved: effects.forget,
        invalidateContacts: effects.contacts,
        refreshLists: effects.refresh,
      },
    },
    () => 'team-1',
    () => 'macro|me@acme.example'
  );
}

it('reads a removal the server says is gone as nothing, and keeps other failures errors', async () => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const removal = vi
    .fn()
    .mockResolvedValueOnce(
      err([{ code: 'removal_unavailable', message: 'gone' }])
    )
    .mockResolvedValueOnce(err([{ code: 'NETWORK_ERROR', message: 'down' }]));
  const read = (id: string) =>
    createRoot((dispose) => ({
      query: source({ removal }).createTrashRemoval(() => id),
      dispose,
    }));

  const gone = read('removal-1');
  await vi.waitFor(() => expect(gone.query.isPending).toBe(false));
  expect([gone.query.isSuccess, gone.query.data]).toEqual([true, null]);
  gone.dispose();

  const failed = read('removal-2');
  await vi.waitFor(() => expect(failed.query.isPending).toBe(false));
  expect([failed.query.isError, failed.query.data]).toEqual([true, undefined]);
  failed.dispose();
});

const refreshed = () =>
  vi.waitFor(() => expect(effects.contacts).toHaveBeenCalledOnce());

it('reads a preview, and a refusal by its code', async () => {
  const preview = vi
    .fn()
    .mockResolvedValueOnce(ok(PREVIEW))
    .mockResolvedValueOnce(
      err([{ code: 'removal_permission_required', message: 'no' }])
    )
    .mockResolvedValueOnce(err([{ code: 'NETWORK_ERROR', message: 'down' }]));
  const removals = source({ preview });

  expect(await removals.preview('link-1')).toEqual({
    ok: true,
    value: PREVIEW,
  });
  expect(await removals.preview('link-1')).toEqual({
    ok: false,
    refusal: 'permission',
  });
  expect(await removals.preview('link-1')).toEqual({
    ok: false,
    refusal: 'failed',
  });
});

it('preserves isSharedInbox on shared mailbox previews', async () => {
  const sharedPreview = {
    ...PREVIEW,
    mailbox: {
      ...MAILBOX,
      linkId: 'link-shared',
      email: 'team@example.com',
      isSharedInbox: true,
    },
  };
  const preview = vi.fn().mockResolvedValueOnce(ok(sharedPreview));
  const removals = source({ preview });

  expect(await removals.preview('link-shared')).toEqual({
    ok: true,
    value: sharedPreview,
  });
});

it('tells a stale preview and a refusal apart from an answer that never came', async () => {
  effects.remove
    .mockRejectedValueOnce(
      new ThrownResultError([{ code: 'removal_preview_stale', message: '' }])
    )
    .mockRejectedValueOnce(
      new ThrownResultError([{ code: 'storage_error', message: '' }])
    )
    .mockRejectedValueOnce(new Error('CRM write could not be confirmed'))
    .mockRejectedValueOnce(
      new ThrownResultError([{ code: 'MUTATION_RETRY_EXHAUSTED', message: '' }])
    );
  const removals = source();
  const remove = () => removals.remove({ preview: PREVIEW, requestKey: 'k' });

  expect(await remove()).toEqual({ ok: false, refusal: 'stale' });
  expect(await remove()).toEqual({ ok: false, refusal: 'failed' });
  expect(await remove()).toEqual({ ok: false, refusal: 'unconfirmed' });
  // The queue gave up after an attempt whose answer may have been lost.
  expect(await remove()).toEqual({ ok: false, refusal: 'unconfirmed' });
  expect(effects.remove).toHaveBeenLastCalledWith(
    { linkId: 'link-1', revision: 'r1', requestKey: 'k' },
    expect.anything(),
    expect.any(Function)
  );
});

it('tells a restore the delete role refuses apart from a removal that is gone', async () => {
  const removals = source();
  const refused = (code: string) => {
    effects.restore.mockRejectedValueOnce(
      new ThrownResultError([{ code, message: '' }])
    );
    return removals.restore({ removalId: 'removal-1' });
  };

  const settings = () => client.getQueryState(CRM_TEAM_SETTINGS_QUERY_KEY);
  client.setQueryData(CRM_TEAM_SETTINGS_QUERY_KEY, {});

  expect(await refused('removal_unavailable')).toEqual({
    ok: false,
    refusal: 'unavailable',
  });
  expect(settings()?.isInvalidated).toBe(false);
  expect(await refused('deletion_permission_required')).toEqual({
    ok: false,
    refusal: 'deletion_permission',
  });
  // The page's delete role was stale: Restore turns off once it is read again.
  expect(settings()?.isInvalidated).toBe(true);
  expect(effects.contacts).not.toHaveBeenCalled();
});

it('drops what a removal took from the cache and the reads it leaves behind', async () => {
  effects.remove.mockResolvedValueOnce({
    payload: {
      removalId: 'removal-1',
      stoppedSharing: true,
      companyIds: ['Company-1'],
      contactIds: ['contact-1'],
      result: SAVED,
    },
    effectsResolved: false,
    cacheRevalidates: false,
    listsReadAgain: false,
  });
  client.setQueryData(crmKeys.company('company-1').queryKey, { id: 'x' });
  client.setQueryData(crmKeys.contact('contact-1').queryKey, { id: 'y' });
  client.setQueryData(crmKeys.company('kept').queryKey, { id: 'z' });
  client.setQueryData(crmKeys.companyContacts('company-1').queryKey, []);

  expect(await source().remove({ preview: PREVIEW, requestKey: 'k' })).toEqual({
    ok: true,
    value: { removalId: 'removal-1', companies: 1, contacts: 1 },
  });
  await refreshed();
  expect(effects.forget).toHaveBeenCalledWith({
    companies: ['Company-1'],
    contacts: ['contact-1'],
  });
  expect(
    client.getQueryData(crmKeys.company('company-1').queryKey)
  ).toBeUndefined();
  expect(
    client.getQueryData(crmKeys.contact('contact-1').queryKey)
  ).toBeUndefined();
  expect(
    client.getQueryData(crmKeys.companyContacts('company-1').queryKey)
  ).toBeUndefined();
  expect(client.getQueryData(crmKeys.company('kept').queryKey)).toEqual({
    id: 'z',
  });
  expect(effects.contacts).toHaveBeenCalled();
});

it('reads again what a removal changed and leaves other CRM reads alone', async () => {
  const removed = (stoppedSharing: boolean) => ({
    payload: {
      removalId: 'removal-1',
      stoppedSharing,
      companyIds: ['company-1'],
      contactIds: [],
      result: SAVED,
    },
    effectsResolved: true,
    cacheRevalidates: true,
    listsReadAgain: false,
  });
  const keys = {
    trash: crmKeys.trash('team-1', 'macro|me@acme.example').queryKey,
    mailboxes: crmKeys.sharedMailboxes('team-1').queryKey,
    company: crmKeys.company('company-1').queryKey,
    privacy: crmKeys.emailPrivacy('team-1', 'macro|me@acme.example').queryKey,
    views: crmKeys.savedViews.queryKey,
    positions: crmKeys.pipelinePositions('pipeline-1', undefined).queryKey,
  };
  const invalidated = () =>
    Object.fromEntries(
      Object.entries(keys).map(([name, key]) => [
        name,
        client.getQueryState(key)?.isInvalidated,
      ])
    );
  const seed = () => {
    for (const key of Object.values(keys)) client.setQueryData(key, []);
  };

  seed();
  effects.remove.mockResolvedValueOnce(removed(false));
  await source().remove({ preview: PREVIEW, requestKey: 'k' });
  await refreshed();
  expect(invalidated()).toEqual({
    trash: true,
    mailboxes: true,
    company: undefined,
    privacy: false,
    views: false,
    positions: false,
  });

  client.clear();
  effects.contacts.mockClear();
  seed();
  effects.remove.mockResolvedValueOnce(removed(true));
  await source().remove({ preview: PREVIEW, requestKey: 'k2' });
  await refreshed();
  expect(invalidated()).toMatchObject({ privacy: true, views: false });
});

it('reports the counts it was shown for a removal the queue sent later', async () => {
  effects.remove.mockResolvedValueOnce({
    payload: undefined,
    effectsResolved: true,
    cacheRevalidates: true,
    listsReadAgain: false,
  });

  expect(await source().remove({ preview: PREVIEW, requestKey: 'k' })).toEqual({
    ok: true,
    value: { removalId: null, companies: 2, contacts: 3 },
  });
  await refreshed();
  expect(effects.forget).not.toHaveBeenCalled();
});

it('restores what was named, keeps restored records in the cache, and reads their pipeline rows again', async () => {
  const pipelineRows = [
    'crm',
    'pipeline',
    'pipe-1',
    'database-editor',
    'table-1',
    'rows',
    { filter: null, sort: [] },
  ] as const;
  const restoredPreview = crmKeys.pipelineRecordPreview(
    'pipe-1',
    'company-1'
  ).queryKey;
  const otherPreview = crmKeys.pipelineRecordPreview(
    'pipe-1',
    'company-2'
  ).queryKey;
  client.setQueryData(pipelineRows, { rows: [], version: 1 });
  client.setQueryData(restoredPreview, null);
  client.setQueryData(otherPreview, { id: 'company-2', name: 'Globex' });
  effects.restore.mockResolvedValueOnce({
    payload: {
      restoredCompanyIds: ['company-1'],
      restoredContactIds: ['contact-1', 'contact-2'],
      skippedCompanies: 1,
      skippedContacts: 0,
      remainingCompanies: 0,
      remainingContacts: 1,
      result: SAVED,
    },
    effectsResolved: false,
    cacheRevalidates: false,
    listsReadAgain: false,
  });

  expect(
    await source().restore({
      removalId: 'removal-1',
      records: [{ type: 'company', id: 'company-1' }],
    })
  ).toEqual({
    ok: true,
    value: {
      counted: true,
      restoredCompanies: 1,
      restoredContacts: 2,
      skippedCompanies: 1,
      skippedContacts: 0,
      remaining: 1,
    },
  });
  expect(effects.restore).toHaveBeenCalledWith(
    {
      removalId: 'removal-1',
      records: [{ id: 'company-1', recordType: 'COMPANY' }],
    },
    expect.anything()
  );
  await refreshed();
  expect(effects.forget).not.toHaveBeenCalled();
  await vi.waitFor(() =>
    expect(client.getQueryState(pipelineRows)?.isInvalidated).toBe(true)
  );
  expect(client.getQueryState(restoredPreview)?.isInvalidated).toBe(true);
  expect(client.getQueryState(otherPreview)?.isInvalidated).toBe(false);
});

it('reads the blocked domains again after a write that can lift or put back a block', async () => {
  const privacy = crmKeys.emailPrivacy(
    'team-1',
    'macro|me@acme.example'
  ).queryKey;
  const blocksRead = async (write: () => Promise<unknown>) => {
    client.clear();
    effects.refresh.mockClear();
    client.setQueryData(privacy, {});
    await write();
    // Reading the lists again is the refresh's last step.
    await vi.waitFor(() => expect(effects.refresh).toHaveBeenCalledOnce());
    return client.getQueryState(privacy)?.isInvalidated;
  };
  const answered = <T>(payload: T) => ({
    payload,
    effectsResolved: true,
    cacheRevalidates: true,
    listsReadAgain: false,
  });
  const removed = answered({
    removalId: 'removal-1',
    stoppedSharing: false,
    companyIds: ['company-1'],
    contactIds: [],
    result: SAVED,
  });

  effects.restore.mockResolvedValueOnce(
    answered({
      restoredCompanyIds: ['company-1'],
      restoredContactIds: [],
      skippedCompanies: 0,
      skippedContacts: 0,
      remainingCompanies: 0,
      remainingContacts: 0,
      result: SAVED,
    })
  );
  expect(
    await blocksRead(() => source().restore({ removalId: 'removal-1' }))
  ).toBe(true);

  effects.remove.mockResolvedValueOnce(removed);
  expect(
    await blocksRead(() =>
      source().remove({
        preview: { ...PREVIEW, archivedCompanies: 1 },
        requestKey: 'k',
      })
    )
  ).toBe(true);

  effects.remove.mockResolvedValueOnce(removed);
  expect(
    await blocksRead(() =>
      source().remove({ preview: PREVIEW, requestKey: 'k2' })
    )
  ).toBe(false);
});

const DELETION = {
  records: [
    { type: 'company' as const, id: 'company-1' },
    { type: 'contact' as const, id: 'contact-9' },
  ],
  companies: 1,
  contacts: 3,
  pipelines: 2,
  discussions: 1,
  domains: ['acme.example'],
  syncedCompanies: 1,
  revision: 'd1',
};

it('previews a deletion, refuses one naming too many records, and reads refusals', async () => {
  const { records, ...counts } = DELETION;
  const previewDeletion = vi
    .fn()
    .mockResolvedValueOnce(ok(counts))
    .mockResolvedValueOnce(
      err([{ code: 'deletion_permission_required', message: 'no' }])
    )
    .mockResolvedValueOnce(
      err([{ code: 'deletion_too_large', message: 'too many' }])
    );
  const removals = source({ previewDeletion });

  expect(await removals.previewDeletion(records)).toEqual({
    ok: true,
    value: DELETION,
  });
  expect(previewDeletion).toHaveBeenCalledWith(records);
  expect(await removals.previewDeletion(records)).toEqual({
    ok: false,
    refusal: 'deletion_permission',
  });
  expect(await removals.previewDeletion(records)).toEqual({
    ok: false,
    refusal: 'too_large',
  });

  const many = Array.from({ length: 501 }, (_, index) => ({
    type: 'contact' as const,
    id: `contact-${index}`,
  }));
  expect(await removals.previewDeletion(many)).toEqual({
    ok: false,
    refusal: 'too_large',
  });
  expect(previewDeletion).toHaveBeenCalledTimes(3);
});

it('reads the delete role again when the delete role refuses a deletion', async () => {
  const { records, ...counts } = DELETION;
  const previewDeletion = vi
    .fn()
    .mockResolvedValueOnce(
      err([{ code: 'deletion_permission_required', message: 'no' }])
    )
    .mockResolvedValueOnce(ok(counts));
  const removals = source({ previewDeletion });
  const settings = () => client.getQueryState(CRM_TEAM_SETTINGS_QUERY_KEY);
  const remove = () =>
    removals.deleteRecords({
      preview: DELETION,
      blockDomains: false,
      requestKey: 'k',
    });

  client.setQueryData(CRM_TEAM_SETTINGS_QUERY_KEY, {});
  expect(await removals.previewDeletion(records)).toEqual({
    ok: false,
    refusal: 'deletion_permission',
  });
  // The page's delete role was stale: Delete turns off once it is read again.
  expect(settings()?.isInvalidated).toBe(true);

  client.setQueryData(CRM_TEAM_SETTINGS_QUERY_KEY, {});
  expect((await removals.previewDeletion(records)).ok).toBe(true);
  effects.delete.mockRejectedValueOnce(
    new ThrownResultError([{ code: 'removal_preview_stale', message: '' }])
  );
  expect(await remove()).toEqual({ ok: false, refusal: 'stale' });
  expect(settings()?.isInvalidated).toBe(false);

  effects.delete.mockRejectedValueOnce(
    new ThrownResultError([
      { code: 'deletion_permission_required', message: '' },
    ])
  );
  expect(await remove()).toEqual({
    ok: false,
    refusal: 'deletion_permission',
  });
  expect(settings()?.isInvalidated).toBe(true);
});

it('deletes what the preview counted and drops it from the cache', async () => {
  effects.delete
    .mockRejectedValueOnce(
      new ThrownResultError([{ code: 'confirmation_required', message: '' }])
    )
    .mockRejectedValueOnce(
      new ThrownResultError([{ code: 'removal_preview_stale', message: '' }])
    )
    .mockResolvedValueOnce({
      payload: {
        removalId: 'removal-2',
        companyIds: ['company-1'],
        contactIds: ['contact-1', 'contact-2', 'contact-9'],
        blockedDomains: ['acme.example'],
        result: SAVED,
      },
      effectsResolved: false,
      cacheRevalidates: false,
      listsReadAgain: false,
    });
  const privacy = crmKeys.emailPrivacy(
    'team-1',
    'macro|me@acme.example'
  ).queryKey;
  client.setQueryData(privacy, {});
  client.setQueryData(crmKeys.company('company-1').queryKey, { id: 'x' });
  const removals = source();
  const remove = () =>
    removals.deleteRecords({
      preview: DELETION,
      blockDomains: true,
      requestKey: 'k',
    });

  // Sent by anything but the person's own session, such as an account manager's.
  expect(await remove()).toEqual({ ok: false, refusal: 'permission' });
  expect(await remove()).toEqual({ ok: false, refusal: 'stale' });
  const deleted = await remove();
  expect(deleted).toEqual({
    ok: true,
    value: {
      removalId: 'removal-2',
      companies: 1,
      contacts: 3,
      deleted: {
        companies: ['company-1'],
        contacts: ['contact-1', 'contact-2', 'contact-9'],
      },
      refresh: expect.any(Function),
    },
  });
  expect(effects.delete).toHaveBeenLastCalledWith(
    {
      records: [
        { id: 'company-1', recordType: 'COMPANY' },
        { id: 'contact-9', recordType: 'CONTACT' },
      ],
      revision: 'd1',
      requestKey: 'k',
      blockDomains: true,
    },
    expect.anything(),
    expect.any(Function)
  );
  if (deleted.ok) deleted.value.refresh();
  await refreshed();
  expect(effects.forget).toHaveBeenCalledWith({
    companies: ['company-1'],
    contacts: ['contact-1', 'contact-2', 'contact-9'],
  });
  expect(
    client.getQueryData(crmKeys.company('company-1').queryKey)
  ).toBeUndefined();
  await vi.waitFor(() =>
    expect(client.getQueryState(privacy)?.isInvalidated).toBe(true)
  );
});

it('drops a deletion approved in an agent’s card from the cache and reads again what it changed', async () => {
  const trash = crmKeys.trash('team-1', 'macro|me@acme.example').queryKey;
  client.setQueryData(trash, []);
  client.setQueryData(crmKeys.company('company-1').queryKey, { id: 'x' });
  client.setQueryData(crmKeys.company('company-2').queryKey, { id: 'y' });

  source().refreshAfterDeletion({
    companies: ['company-1'],
    contacts: ['contact-1'],
  });
  await refreshed();
  expect(effects.forget).toHaveBeenCalledWith({
    companies: ['company-1'],
    contacts: ['contact-1'],
  });
  expect(
    client.getQueryData(crmKeys.company('company-1').queryKey)
  ).toBeUndefined();
  expect(client.getQueryData(crmKeys.company('company-2').queryKey)).toEqual({
    id: 'y',
  });
  await vi.waitFor(() =>
    expect(client.getQueryState(trash)?.isInvalidated).toBe(true)
  );
  await vi.waitFor(() =>
    expect(effects.refresh).toHaveBeenCalledWith(false, 'any', {
      cacheRevalidates: false,
      listsReadAgain: false,
    })
  );
});

it('reports the counts it was shown for a deletion the queue sent later', async () => {
  effects.delete.mockResolvedValueOnce({
    payload: undefined,
    effectsResolved: true,
    cacheRevalidates: true,
    listsReadAgain: false,
  });
  client.setQueryData(crmKeys.company('company-1').queryKey, { id: 'x' });

  const deleted = await source().deleteRecords({
    preview: DELETION,
    blockDomains: false,
    requestKey: 'k',
  });
  expect(deleted).toEqual({
    ok: true,
    value: {
      removalId: null,
      companies: 1,
      contacts: 3,
      deleted: { companies: ['company-1'], contacts: ['contact-9'] },
      refresh: expect.any(Function),
    },
  });
  if (deleted.ok) deleted.value.refresh();
  await refreshed();
  expect(effects.forget).not.toHaveBeenCalled();
  expect(
    client.getQueryData(crmKeys.company('company-1').queryKey)
  ).toBeUndefined();
});

it('never reads a deleted record again for the page that showed it, and drops its reads once the page has left', async () => {
  effects.delete.mockResolvedValueOnce({
    payload: {
      removalId: 'removal-3',
      companyIds: ['company-1'],
      contactIds: [],
      blockedDomains: [],
      result: SAVED,
    },
    effectsResolved: true,
    cacheRevalidates: true,
    listsReadAgain: false,
  });
  const read = vi.fn(async () => ({ id: 'company-1' }));
  const page = new QueryObserver(client, {
    queryKey: crmKeys.company('company-1').queryKey,
    queryFn: read,
  });
  const leave = page.subscribe(() => {});
  await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());

  const deleted = await source().deleteRecords({
    preview: DELETION,
    blockDomains: false,
    requestKey: 'k',
  });
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(effects.contacts).not.toHaveBeenCalled();
  leave();
  if (deleted.ok) deleted.value.refresh();
  await refreshed();

  expect(read).toHaveBeenCalledOnce();
  expect(
    client.getQueryData(crmKeys.company('company-1').queryKey)
  ).toBeUndefined();
});
