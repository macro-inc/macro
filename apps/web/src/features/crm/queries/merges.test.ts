import { ThrownResultError } from '@core/util/result';
import { QueryClient, QueryObserver } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { beforeEach, expect, it, vi } from 'vitest';
import type { MergeRecordType } from '../core/merge';
import { crmKeys } from './keys';
import { createMergeCommands } from './merges';

const effects = vi.hoisted(() => ({
  commit: vi.fn(),
  forget: vi.fn(async () => {}),
  contacts: vi.fn(async () => {}),
  refresh: vi.fn(async () => {}),
}));
vi.mock('@service-storage/graphql-crm-edits', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('@service-storage/graphql-crm-edits')
  >()),
  commitGraphqlCrmMerge: effects.commit,
}));
vi.mock('@service-storage/crm-record-merge', () => ({
  forgetMergedCrmRecords: effects.forget,
}));
vi.mock('@service-storage/crm-contacts', () => ({
  invalidateCachedCrmContacts: effects.contacts,
}));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: effects.refresh,
}));

let client: QueryClient;
beforeEach(() => {
  vi.clearAllMocks();
  effects.commit.mockReset();
  client = new QueryClient();
});

function commandsWith(
  storage: Record<string, unknown>,
  recordType: MergeRecordType = 'company'
) {
  return createMergeCommands(
    {
      client,
      storage: storage as never,
      hasLiveCache: () => false,
    },
    recordType
  );
}

function committed(
  survivorId: string,
  mergedIds: string[],
  effectsResolved = false
) {
  return {
    payload: { survivorId, mergedIds, mergeId: 'm' },
    effectsResolved,
    cacheRevalidates: false,
    listsReadAgain: false,
  };
}

it('reviews a company merge and reads a refusal by its code', async () => {
  const previewCrmMerge = vi
    .fn()
    .mockResolvedValueOnce(ok({ revision: 'r', conflicts: [], blocked: null }))
    .mockResolvedValueOnce(
      err([
        {
          code: 'merge_conflict',
          message: 'no',
          blocked: { kind: 'same_address_people', people: [] },
        },
      ])
    );
  const commands = commandsWith({ previewCrmMerge });

  expect(
    await commands.review({ survivorId: 'kept', sourceIds: ['old'] })
  ).toEqual({
    ok: true,
    value: { revision: 'r', conflicts: [], blocked: null },
  });
  expect(previewCrmMerge).toHaveBeenCalledWith({
    recordType: 'company',
    survivorId: 'kept',
    sourceIds: ['old'],
  });
  expect(
    await commands.review({ survivorId: 'kept', sourceIds: ['old'] })
  ).toEqual({
    ok: false,
    refusal: {
      code: 'merge_conflict',
      blocked: { kind: 'same_address_people', people: [] },
      currentId: null,
    },
  });
});

it('reviews a merge of people, reading people under other companies and a kind it doesn’t know', async () => {
  const people = [
    {
      contactId: 'c1',
      name: 'Pat',
      companyId: 'other',
      companyName: 'Other Co',
    },
  ];
  const previewCrmMerge = vi
    .fn()
    .mockResolvedValueOnce(
      ok({
        revision: 'r',
        conflicts: [],
        blocked: { kind: 'different_companies', people },
      })
    )
    .mockResolvedValueOnce(
      err([
        {
          code: 'merge_conflict',
          message: 'no',
          blocked: { kind: 'something_new', items: [1] },
        },
      ])
    );
  const commands = commandsWith({ previewCrmMerge }, 'contact');

  expect(
    await commands.review({ survivorId: 'pat', sourceIds: ['pat-l'] })
  ).toEqual({
    ok: true,
    value: {
      revision: 'r',
      conflicts: [],
      blocked: { kind: 'different_companies', people },
    },
  });
  expect(previewCrmMerge).toHaveBeenCalledWith({
    recordType: 'contact',
    survivorId: 'pat',
    sourceIds: ['pat-l'],
  });
  expect(
    await commands.review({ survivorId: 'pat', sourceIds: ['pat-l'] })
  ).toEqual({
    ok: false,
    refusal: {
      code: 'merge_conflict',
      blocked: { kind: 'unknown' },
      currentId: null,
    },
  });
});

it('after a merge of people, forgets them and drops their unopened reads', async () => {
  const merged = crmKeys.contact('pat-l').queryKey;
  const kept = crmKeys.contact('pat').queryKey;
  client.setQueryData(merged, { id: 'pat-l', name: 'Pat L.' });
  client.setQueryData(kept, { id: 'pat', name: 'Pat Lee' });
  effects.commit.mockResolvedValue(committed('pat', ['PAT-L']));
  const commands = commandsWith({}, 'contact');

  await commands.commit({
    survivorId: 'pat',
    sourceIds: ['PAT-L'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });

  expect(effects.commit).toHaveBeenCalledWith(
    expect.objectContaining({ recordType: 'CONTACT', survivorId: 'pat' }),
    expect.anything(),
    expect.any(Function)
  );
  expect(effects.forget).toHaveBeenCalledWith({
    companies: [],
    contacts: ['pat-l'],
  });
  expect(client.getQueryState(merged)).toBeUndefined();
  expect(client.getQueryData(kept)).toEqual({ id: 'pat', name: 'Pat Lee' });
  await vi.waitFor(() => expect(effects.refresh).toHaveBeenCalled());
});

it('uses committed tombstones and skips an already revalidated list', async () => {
  effects.commit.mockResolvedValue({
    ...committed('kept', ['OLD-1'], true),
    listsReadAgain: true,
  });
  const invalidate = vi.spyOn(client, 'invalidateQueries');
  const commands = commandsWith({});

  const answer = await commands.commit({
    survivorId: 'kept',
    sourceIds: ['OLD-1'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'stop',
  });

  expect(answer).toEqual({
    ok: true,
    value: { survivorId: 'kept', mergedIds: ['OLD-1'] },
  });
  expect(effects.commit).toHaveBeenCalledWith(
    {
      recordType: 'COMPANY',
      survivorId: 'kept',
      sourceIds: ['OLD-1'],
      revision: 'r',
      requestKey: 'key',
      sharingRules: 'STOP',
    },
    expect.anything(),
    expect.any(Function)
  );
  // The lists read again behind the answer.
  await vi.waitFor(() =>
    expect(invalidate).toHaveBeenCalledWith({ queryKey: crmKeys._def })
  );
  expect(effects.forget).not.toHaveBeenCalled();
  expect(effects.contacts).toHaveBeenCalled();
  expect(effects.refresh).not.toHaveBeenCalled();
});

it.each([
  [true, false],
  [false, true],
])(
  'reads the lists itself only if the read behind the answer failed (read: %s)',
  async (read, readsItself) => {
    let finishRead: (read: boolean) => void = () => {};
    effects.commit.mockResolvedValue({
      ...committed('kept', ['old'], true),
      listsRead: new Promise<boolean>((resolve) => {
        finishRead = resolve;
      }),
    });
    const invalidate = vi.spyOn(client, 'invalidateQueries');

    await commandsWith({}).commit({
      survivorId: 'kept',
      sourceIds: ['old'],
      revision: 'r',
      requestKey: 'key',
      sharingRules: 'keep',
    });
    await vi.waitFor(() =>
      expect(invalidate).toHaveBeenCalledWith({ queryKey: crmKeys._def })
    );
    expect(effects.refresh).not.toHaveBeenCalled();
    finishRead(read);

    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(effects.refresh.mock.calls.length > 0).toBe(readsItself);
  }
);

it('answers a commit once the server merged, while open lists still read again', async () => {
  effects.commit.mockResolvedValue(committed('kept', ['old']));
  const stale = crmKeys.company('old').queryKey;
  client.setQueryData(stale, { id: 'old', name: 'Old Co' });
  effects.refresh.mockImplementationOnce(() => new Promise<void>(() => {}));
  const commands = commandsWith({});

  const answer = await commands.commit({
    survivorId: 'kept',
    sourceIds: ['old'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });

  expect(answer.ok).toBe(true);
  expect(client.getQueryState(stale)).toBeUndefined();
  await vi.waitFor(() => expect(effects.refresh).toHaveBeenCalled());
});

it('tells the dialog when the queue holds a commit to send later', async () => {
  effects.commit.mockImplementation(
    async (_input: unknown, _span: unknown, onQueued?: () => void) => {
      onQueued?.();
      return committed('kept', ['old']);
    }
  );
  const onHeld = vi.fn();
  const commands = commandsWith({});

  const answer = await commands.commit(
    {
      survivorId: 'kept',
      sourceIds: ['old'],
      revision: 'r',
      requestKey: 'key',
      sharingRules: 'keep',
    },
    onHeld
  );

  expect(onHeld).toHaveBeenCalledOnce();
  expect(answer.ok).toBe(true);
});

it('changes nothing locally when a commit is refused', async () => {
  effects.commit.mockRejectedValue(
    new ThrownResultError([{ code: 'merge_preview_stale', message: 'stale' }])
  );
  const commands = commandsWith({});

  const answer = await commands.commit({
    survivorId: 'kept',
    sourceIds: ['old'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });

  expect(answer).toMatchObject({
    ok: false,
    refusal: { code: 'merge_preview_stale' },
  });
  expect(effects.forget).not.toHaveBeenCalled();
  expect(effects.refresh).not.toHaveBeenCalled();
});

it('reads an unchecked rollout as its own refusal, not an unconfirmed merge', async () => {
  effects.commit.mockRejectedValue(
    new ThrownResultError([
      { code: 'merge_availability_unknown', message: 'try again' },
    ])
  );
  const commands = commandsWith({});

  const answer = await commands.commit({
    survivorId: 'kept',
    sourceIds: ['old'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });

  expect(answer).toMatchObject({
    ok: false,
    refusal: { code: 'merge_availability_unknown' },
  });
});

it('drops the merged company’s unopened reads, so its next open fetches and moves', async () => {
  const merged = crmKeys.company('old-1').queryKey;
  const mergedPeople = crmKeys.companyContacts('old-1').queryKey;
  const kept = crmKeys.company('kept').queryKey;
  client.setQueryData(merged, { id: 'old-1', name: 'Old Co' });
  client.setQueryData(mergedPeople, { contacts: [] });
  client.setQueryData(kept, { id: 'kept', name: 'Kept Co' });
  const open = crmKeys.company('old-2').queryKey;
  const fetchOpen = vi.fn(async () => ({ id: 'kept', name: 'Kept Co' }));
  const observer = new QueryObserver(client, {
    queryKey: open,
    queryFn: fetchOpen,
    staleTime: 60_000,
  });
  const unsubscribe = observer.subscribe(() => {});
  await vi.waitFor(() => expect(fetchOpen).toHaveBeenCalledTimes(1));
  effects.commit.mockResolvedValue(committed('kept', ['old-1', 'old-2'], true));
  const commands = commandsWith({});

  await commands.commit({
    survivorId: 'kept',
    sourceIds: ['old-1', 'old-2'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });

  expect(client.getQueryState(merged)).toBeUndefined();
  expect(client.getQueryState(mergedPeople)).toBeUndefined();
  expect(client.getQueryData(kept)).toEqual({ id: 'kept', name: 'Kept Co' });
  await vi.waitFor(() => expect(fetchOpen).toHaveBeenCalledTimes(2));
  unsubscribe();
});

it('reads a commit with no merge code as unconfirmed, since it may have gone through', async () => {
  effects.commit.mockRejectedValue(new Error('unavailable'));
  const commands = commandsWith({});

  const answer = await commands.commit({
    survivorId: 'kept',
    sourceIds: ['old'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });

  expect(answer).toMatchObject({
    ok: false,
    refusal: { code: 'merge_unconfirmed' },
  });
});

it('reads a review whose answer never came as unanswered, not as a refusal', async () => {
  const commands = commandsWith({
    previewCrmMerge: vi.fn(async () =>
      err([{ code: 'NETWORK_ERROR', message: 'Failed to fetch' }])
    ),
  });

  expect(
    await commands.review({ survivorId: 'kept', sourceIds: ['old'] })
  ).toMatchObject({ ok: false, refusal: { code: 'merge_unconfirmed' } });
});

it('reviews whom people sharing an address keep only once someone chose, and reads their groups', async () => {
  const group = {
    addresses: ['pat@shared.example.com'],
    people: [],
    keep: 'pat',
    review: null,
    blocked: { kind: 'archived_people', contactIds: ['lee'] },
  };
  const later = { ...group, blocked: { kind: 'newer_reason' } };
  const previewCrmMerge = vi.fn(async () =>
    ok({
      revision: 'r',
      conflicts: [],
      blocked: { kind: 'same_address_people', people: [] },
      peopleMerges: { groups: [group, later], maxGroups: 50 },
    })
  );
  const commands = commandsWith({ previewCrmMerge });

  await commands.review({ survivorId: 'kept', sourceIds: ['old'] });
  const answer = await commands.review({
    survivorId: 'kept',
    sourceIds: ['old'],
    keepPeople: ['lee'],
  });

  expect(previewCrmMerge).toHaveBeenNthCalledWith(1, {
    recordType: 'company',
    survivorId: 'kept',
    sourceIds: ['old'],
  });
  expect(previewCrmMerge).toHaveBeenNthCalledWith(2, {
    recordType: 'company',
    survivorId: 'kept',
    sourceIds: ['old'],
    keepPeople: ['lee'],
  });
  expect(answer.ok && answer.value.peopleMerges?.groups).toEqual([
    group,
    { ...later, blocked: { kind: 'unknown' } },
  ]);
});

it('commits people merged with the companies, and reads them again after', async () => {
  effects.commit.mockResolvedValue(committed('kept', ['old']));
  const merged = crmKeys.contact('pat-old').queryKey;
  client.setQueryData(merged, { id: 'pat-old' });
  const commands = commandsWith({});

  await commands.commit({
    survivorId: 'kept',
    sourceIds: ['old'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });
  await commands.commit({
    survivorId: 'kept',
    sourceIds: ['old'],
    revision: 'r',
    requestKey: 'key-2',
    sharingRules: 'keep',
    people: [
      { survivorId: 'pat-kept', sourceIds: ['pat-old'], sharingRules: 'stop' },
    ],
  });

  const [[withoutPeople], [withPeople]] = effects.commit.mock.calls;
  expect(
    withoutPeople,
    'a commit without people sends nothing an older server would refuse'
  ).not.toHaveProperty('people');
  expect(withPeople.people).toEqual([
    { survivorId: 'pat-kept', sourceIds: ['pat-old'], sharingRules: 'STOP' },
  ]);
  await vi.waitFor(() =>
    expect(effects.forget).toHaveBeenLastCalledWith({
      companies: ['old'],
      contacts: ['pat-old'],
    })
  );
  expect(client.getQueryState(merged)).toBeUndefined();
});

it('invalidates pipeline rows and record previews for both merged source and survivor after a merge', async () => {
  effects.commit.mockResolvedValue(committed('kept', ['old']));
  const pipelineRows = [
    'crm',
    'pipeline',
    'pipe-1',
    'database-editor',
    'table-1',
    'rows',
    { filter: null, sort: [{ column: 'col-1', direction: 'ascending' }] },
  ] as const;
  const survivorPreview = crmKeys.pipelineRecordPreview(
    'pipe-1',
    'kept'
  ).queryKey;
  const retiredPreview = crmKeys.pipelineRecordPreview(
    'pipe-1',
    'old'
  ).queryKey;
  client.setQueryData(pipelineRows, { rows: [], version: 1 });
  client.setQueryData(survivorPreview, { id: 'kept', name: 'Before' });
  client.setQueryData(retiredPreview, { id: 'old', name: 'Old' });

  await commandsWith({}).commit({
    survivorId: 'kept',
    sourceIds: ['old'],
    revision: 'r',
    requestKey: 'key',
    sharingRules: 'keep',
  });

  await vi.waitFor(() => {
    expect(client.getQueryState(pipelineRows)?.isInvalidated).toBe(true);
    expect(client.getQueryState(survivorPreview)?.isInvalidated).toBe(true);
    expect(client.getQueryState(retiredPreview)?.isInvalidated).toBe(true);
  });
});
