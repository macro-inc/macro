import { setImmediate } from 'node:timers/promises';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import { QueryClient, QueryObserver } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { expect, it } from 'vitest';
import {
  contactEditDetailsFilter,
  updateContactEditDetails,
} from './contact-edit-refresh';
import { saveContactPhones } from './contacts';
import { crmKeys } from './keys';

const before: CrmContactResponse = {
  id: 'contact-1',
  companyId: 'company-1',
  email: 'old@example.com',
  name: 'Example person',
  hidden: true,
  createdAt: '2026-10-01',
  updatedAt: '2026-10-01',
  firstInteraction: '2026-10-01',
  lastInteraction: '2026-10-01',
};
const after = {
  ...before,
  companyId: 'company-2',
  email: 'new@example.com',
  updatedAt: '2026-10-02',
};
const company = (
  id: string,
  contacts: CrmContactResponse[]
): CrmCompanyResponse => ({
  id,
  contacts,
  teamId: 'team-1',
  hidden: false,
  emailSync: true,
  domains: [],
  createdAt: '2026-10-01',
  updatedAt: '2026-10-01',
});

it('moves only the committed contact and clears the old address lookup without merging another contact', async () => {
  const client = new QueryClient();
  const duplicate = { ...before, id: 'contact-2' };
  client.setQueryData(crmKeys.contact(before.id).queryKey, before);
  client.setQueryData(
    crmKeys.company('company-1').queryKey,
    company('company-1', [before, duplicate])
  );
  client.setQueryData(
    crmKeys.company('company-2').queryKey,
    company('company-2', [])
  );
  client.setQueryData(
    crmKeys.company('unrelated').queryKey,
    company('unrelated', [])
  );
  client.setQueryData(
    crmKeys.contactByEmail('team-1', before.email!).queryKey,
    before
  );
  client.setQueryData(
    crmKeys.contactByEmail('team-2', before.email!).queryKey,
    duplicate
  );
  expect(
    await updateContactEditDetails(client, before, after, () => true)
  ).toBe(true);
  expect(client.getQueryData(crmKeys.contact(before.id).queryKey)).toEqual(
    after
  );
  expect(
    client.getQueryData<CrmCompanyResponse>(
      crmKeys.company('company-1').queryKey
    )?.contacts
  ).toEqual([duplicate]);
  expect(
    client.getQueryData<CrmCompanyResponse>(
      crmKeys.company('company-2').queryKey
    )?.contacts
  ).toEqual([after]);
  expect(
    client.getQueryData(
      crmKeys.contactByEmail('team-1', before.email!).queryKey
    )
  ).toBeNull();
  expect(
    client.getQueryData(
      crmKeys.contactByEmail('team-2', before.email!).queryKey
    )
  ).toEqual(duplicate);
  expect(
    client.getQueryState(crmKeys.company('unrelated').queryKey)?.isInvalidated
  ).toBe(false);
  client.clear();
});

it('cancels a slow pre-edit detail read before applying success', async () => {
  const client = new QueryClient();
  const key = crmKeys.contact(before.id).queryKey;
  client.setQueryData(key, before);
  let release!: (contact: CrmContactResponse) => void;
  const read = client
    .fetchQuery({
      queryKey: key,
      queryFn: () =>
        new Promise<CrmContactResponse>((resolve) => {
          release = resolve;
        }),
    })
    .catch(() => undefined);
  await updateContactEditDetails(client, before, after, () => true);
  release(before);
  await read;
  expect(client.getQueryData(key)).toEqual(after);
  client.clear();
});

it('ignores a late response after session replacement or a newer committed edit', async () => {
  const client = new QueryClient();
  const key = crmKeys.contact(before.id).queryKey;
  client.setQueryData(key, before);
  expect(
    await updateContactEditDetails(client, before, after, () => false)
  ).toBe(false);
  expect(client.getQueryData(key)).toEqual(before);
  const newer = {
    ...after,
    email: null,
    companyId: null,
    updatedAt: '2026-10-03',
  };
  client.setQueryData(key, newer);
  expect(
    await updateContactEditDetails(client, before, after, () => true)
  ).toBe(false);
  expect(client.getQueryData(key)).toEqual(newer);
  client.clear();
});

it('scopes invalidation to both company sides, contact identity and affected addresses', () => {
  const client = new QueryClient();
  for (const key of [
    crmKeys.contact(before.id).queryKey,
    crmKeys.contact('other').queryKey,
    crmKeys.company('company-1').queryKey,
    crmKeys.company('company-2').queryKey,
    crmKeys.company('other').queryKey,
    ['settings'],
  ])
    client.setQueryData(key, {});
  expect(
    client
      .getQueryCache()
      .findAll({ predicate: contactEditDetailsFilter(client, before, after) })
      .map((query) => query.queryKey)
  ).toEqual([
    crmKeys.contact(before.id).queryKey,
    crmKeys.company('company-1').queryKey,
    crmKeys.company('company-2').queryKey,
  ]);
  client.clear();
});

it('keeps a newer archive and name when an older field response arrives without a changed archive timestamp', async () => {
  const client = new QueryClient();
  const key = crmKeys.contact(before.id).queryKey;
  const newer = { ...before, hidden: true, name: 'Renamed person' };
  client.setQueryData(key, newer);
  const stale = { ...after, hidden: false, name: 'Old person' };
  await updateContactEditDetails(client, before, stale, () => true);
  expect(client.getQueryData(key)).toEqual({
    ...after,
    hidden: true,
    name: 'Renamed person',
  });
  client.clear();
});

it('recognizes conflicting intermediate fields and includes their parent for authoritative refresh', async () => {
  const client = new QueryClient();
  client.setQueryData(crmKeys.contact(before.id).queryKey, before);
  for (const id of ['company-1', 'company-2', 'company-3'])
    client.setQueryData(
      crmKeys.company(id).queryKey,
      company(id, id === before.companyId ? [before] : [])
    );
  await updateContactEditDetails(client, before, after, () => true);
  const latest = { ...after, companyId: 'company-3', updatedAt: '2026-10-03' };
  const predicate = contactEditDetailsFilter(client, before, latest);
  expect(
    await updateContactEditDetails(
      client,
      before,
      latest,
      () => true,
      predicate
    )
  ).toBe(false);
  expect(
    client
      .getQueryCache()
      .findAll({ predicate })
      .map((query) => query.queryKey)
  ).toContainEqual(crmKeys.company('company-2').queryKey);
  client.clear();
});

it('cancels an intermediate parent read even before that company has cached data', async () => {
  const client = new QueryClient();
  client.setQueryData(crmKeys.contact(before.id).queryKey, after);
  const key = crmKeys.company('company-2').queryKey;
  let release!: (value: CrmCompanyResponse) => void;
  const read = client
    .fetchQuery({
      queryKey: key,
      queryFn: () =>
        new Promise<CrmCompanyResponse>((resolve) => {
          release = resolve;
        }),
    })
    .catch(() => undefined);
  const latest = { ...after, companyId: 'company-3', updatedAt: '2026-10-03' };
  await updateContactEditDetails(client, before, latest, () => true);
  release(company('company-2', [after]));
  await read;
  expect(client.getQueryData(key)).toBeUndefined();
  client.clear();
});

it('applies confirmed fields when an overlapping rename has a later transaction timestamp', async () => {
  const client = new QueryClient();
  const key = crmKeys.contact(before.id).queryKey;
  client.setQueryData(key, {
    ...before,
    name: 'Renamed person',
    updatedAt: '2026-10-04',
  });
  expect(
    await updateContactEditDetails(client, before, after, () => true)
  ).toBe(true);
  expect(client.getQueryData(key)).toEqual({
    ...after,
    name: 'Renamed person',
  });
  client.clear();
});

it('publishes personal-provider eligibility with a committed email addition', async () => {
  const client = new QueryClient();
  const blank = { ...before, email: null, personalEmail: false };
  const saved = {
    ...blank,
    email: `contact@${'gmail.com'}`,
    personalEmail: true,
  };
  client.setQueryData(crmKeys.contact(blank.id).queryKey, blank);
  expect(await updateContactEditDetails(client, blank, saved, () => true)).toBe(
    true
  );
  expect(
    client.getQueryData<CrmContactResponse>(crmKeys.contact(blank.id).queryKey)
      ?.personalEmail
  ).toBe(true);
  client.clear();
});

it('publishes a removed address and clears only its lookup', async () => {
  const client = new QueryClient();
  const held = {
    ...before,
    emails: ['old@example.com', 'second@example.org', 'third@example.org'],
    companyDomain: true,
    companyDomainEmails: ['old@example.com'],
  };
  const removed = {
    ...held,
    emails: ['old@example.com', 'third@example.org'],
    updatedAt: '2026-10-02',
  };
  client.setQueryData(crmKeys.contact(held.id).queryKey, held);
  for (const email of held.emails)
    client.setQueryData(crmKeys.contactByEmail('team-1', email).queryKey, held);
  expect(
    await updateContactEditDetails(client, held, removed, () => true)
  ).toBe(true);
  expect(client.getQueryData(crmKeys.contact(held.id).queryKey)).toEqual(
    removed
  );
  expect(
    client.getQueryData(
      crmKeys.contactByEmail('team-1', 'second@example.org').queryKey
    )
  ).toBeNull();
  expect(
    client.getQueryData(
      crmKeys.contactByEmail('team-1', 'third@example.org').queryKey
    )
  ).toEqual(removed);
  expect(
    client.getQueryData(
      crmKeys.contactByEmail('team-1', 'old@example.com').queryKey
    )
  ).toEqual(removed);
  client.clear();
});

it('publishes a new primary with its eligibility and keeps the demoted address resolvable', async () => {
  const client = new QueryClient();
  const held = {
    ...before,
    emails: ['old@example.com', 'second@example.org'],
    companyDomain: false,
    companyDomainEmails: [],
  };
  const promoted = {
    ...held,
    email: 'second@example.org',
    emails: ['second@example.org', 'old@example.com'],
    updatedAt: '2026-10-02',
  };
  client.setQueryData(crmKeys.contact(held.id).queryKey, held);
  client.setQueryData(
    crmKeys.contactByEmail('team-1', 'old@example.com').queryKey,
    held
  );
  expect(
    await updateContactEditDetails(client, held, promoted, () => true)
  ).toBe(true);
  expect(
    client.getQueryData(
      crmKeys.contactByEmail('team-1', 'old@example.com').queryKey
    )
  ).toEqual(promoted);
  client.clear();
});

it('leaves an address list changed by another edit for an authoritative refresh', async () => {
  const client = new QueryClient();
  const key = crmKeys.contact(before.id).queryKey;
  const held = { ...before, emails: ['old@example.com'] };
  const concurrent = {
    ...held,
    emails: ['old@example.com', 'other@example.org'],
  };
  const added = {
    ...held,
    emails: ['old@example.com', 'second@example.org'],
    updatedAt: '2026-10-02',
  };
  client.setQueryData(key, concurrent);
  expect(await updateContactEditDetails(client, held, added, () => true)).toBe(
    false
  );
  expect(client.getQueryData(key)).toEqual(concurrent);
  client.clear();
});

it('moves a contact out of the Team list it left and refreshes the one it joins', async () => {
  const client = new QueryClient();
  const team = (companyId: string) => [
    ...crmKeys.companyContacts(companyId).queryKey,
    false,
    '',
  ];
  const other = { ...before, id: 'contact-2' };
  const page = (contacts: CrmContactResponse[]) => ({
    pages: [{ contacts, nextCursor: null, search: '' }],
    pageParams: [null],
  });
  client.setQueryData(team('company-1'), page([before, other]));
  client.setQueryData(team('company-2'), page([]));
  client.setQueryData(team('unrelated'), page([]));
  expect(
    client
      .getQueryCache()
      .findAll({ predicate: contactEditDetailsFilter(client, before, after) })
      .map((query) => query.queryKey)
  ).toEqual([team('company-1'), team('company-2')]);

  expect(
    await updateContactEditDetails(client, before, after, () => true)
  ).toBe(true);
  expect(client.getQueryData(team('company-1'))).toEqual(page([other]));
  expect(client.getQueryState(team('company-2'))?.isInvalidated).toBe(true);
  expect(client.getQueryState(team('unrelated'))?.isInvalidated).toBe(false);
  client.clear();
});

it("patches a contact's new address in place in its Team list", async () => {
  const client = new QueryClient();
  const key = [...crmKeys.companyContacts('company-1').queryKey, false, ''];
  client.setQueryData(key, {
    pages: [{ contacts: [before], nextCursor: null, search: '' }],
    pageParams: [null],
  });
  const edited = {
    ...before,
    email: 'new@example.com',
    updatedAt: '2026-10-02',
  };
  expect(
    await updateContactEditDetails(client, before, edited, () => true)
  ).toBe(true);
  expect(
    client.getQueryData<{ pages: { contacts: CrmContactResponse[] }[] }>(key)
      ?.pages[0].contacts[0].email
  ).toBe('new@example.com');
  client.clear();
});

it.each(['cached email miss', 'cold contact detail'] as const)(
  'restarts a %s read after phone import and prevents its stale answer from winning',
  async (kind) => {
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const key =
      kind === 'cached email miss'
        ? crmKeys.contactByEmail('team-1', before.email!).queryKey
        : crmKeys.contact(before.id).queryKey;
    if (kind === 'cached email miss') client.setQueryData(key, null);
    const saved: CrmContactResponse = {
      ...before,
      phones: [{ phone: '+12025550143', formatted: '+1 202-555-0143' }],
    };
    let releaseStale!: (value: CrmContactResponse) => void;
    let releaseFresh!: (value: CrmContactResponse) => void;
    let startedFresh!: () => void;
    const freshStarted = new Promise<void>((resolve) => {
      startedFresh = resolve;
    });
    let reads = 0;
    const observer = new QueryObserver<CrmContactResponse | null>(client, {
      queryKey: key,
      queryFn: () => {
        reads += 1;
        if (reads === 1)
          return new Promise<CrmContactResponse>((resolve) => {
            releaseStale = resolve;
          });
        startedFresh();
        return new Promise<CrmContactResponse>((resolve) => {
          releaseFresh = resolve;
        });
      },
    });
    const unsubscribe = observer.subscribe(() => {});
    await saveContactPhones(
      { client, storage: { setContactPhones: async () => ok(saved) } },
      before.id,
      ['+12025550143'],
      true
    );
    await freshStarted;
    releaseStale(before);
    const refreshed = new Promise<void>((resolve) => {
      const stop = observer.subscribe((result) => {
        if (result.data === saved) {
          stop();
          resolve();
        }
      });
    });
    releaseFresh(saved);
    await refreshed;
    expect(client.getQueryData(key)).toEqual(saved);
    expect(reads).toBe(2);
    unsubscribe();
    client.clear();
  }
);

it('serializes a removal and an overlapping import before publishing their answers', async () => {
  const client = new QueryClient();
  const key = crmKeys.contact(before.id).queryKey;
  const removed = { ...before, phones: [] };
  const added = {
    ...before,
    phones: [{ phone: '+12025550143', formatted: '+1 202-555-0143' }],
  };
  client.setQueryData(key, before);
  const removalStarted = Promise.withResolvers<void>();
  const removalResponse = Promise.withResolvers<void>();
  let appended = false;
  const deps = {
    client,
    storage: {
      setContactPhones: async ({ append }: { append?: boolean }) => {
        if (append) {
          appended = true;
          return ok(added);
        }
        removalStarted.resolve();
        await removalResponse.promise;
        return ok(removed);
      },
    },
  };
  const removal = saveContactPhones(deps, before.id, []);
  await removalStarted.promise;
  const addition = saveContactPhones(deps, before.id, ['+12025550143'], true);
  await setImmediate();
  const appendedBeforeRemoval = appended;
  removalResponse.resolve();
  await Promise.all([removal, addition]);
  expect(appendedBeforeRemoval).toBe(false);
  expect(client.getQueryData(key)).toEqual(added);
  client.clear();
});
