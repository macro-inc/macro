import { cleanup, render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useCompanyContactsQuery } from './company-contacts';
import {
  useContactQuery,
  useCrmContactByEmailQuery,
  useSetContactLinkedinMutation,
  useSetContactNameMutation,
  useSetContactRoleMutation,
} from './contacts';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';

vi.mock('@service-storage/crm-contacts', () => ({
  invalidateCachedCrmContacts: async () => undefined,
}));
const refreshGraphqlLists = vi.hoisted(() =>
  vi.fn(async (_options: { where: (body: unknown) => boolean }) => undefined)
);
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: refreshGraphqlLists,
}));

const storage = { getContact: vi.fn(), getContactByEmail: vi.fn() };
let client: QueryClient;

beforeEach(() => {
  storage.getContact.mockReset();
  storage.getContactByEmail.mockReset();
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
});
afterEach(() => {
  cleanup();
  client.clear();
});

const company = {
  id: 'company-1',
  name: 'Example company',
  domain: 'example.com',
  hidden: false,
};
const contact = {
  id: 'contact-1',
  companyId: 'company-1',
  email: 'person@example.com',
  name: 'Example person',
  hidden: false,
  createdAt: '2026-10-01',
  updatedAt: '2026-10-02',
  firstInteraction: '2026-10-01',
  lastInteraction: '2026-10-01',
};

function mountByEmail() {
  const deps = { storage, client } as unknown as CrmRecordDependencies;
  function Probe() {
    useCrmContactByEmailQuery(
      deps,
      () => 'team-1',
      () => contact.email,
      () => true
    );
    return null;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Probe />
    </QueryClientProvider>
  ));
}

it("primes a contact's detail and keeps its company summary", async () => {
  const key = crmKeys.contact(contact.id).queryKey;
  client.setQueryData(key, { ...contact, name: 'Old name', company });
  storage.getContactByEmail.mockResolvedValue(ok({ contact }));

  mountByEmail();

  await vi.waitFor(() =>
    expect(client.getQueryData(key)).toEqual({ ...contact, company })
  );
});

it('drops the summary of a company the contact left', async () => {
  const key = crmKeys.contact(contact.id).queryKey;
  client.setQueryData(key, { ...contact, company });
  const moved = { ...contact, companyId: 'company-2' };
  storage.getContactByEmail.mockResolvedValue(ok({ contact: moved }));

  mountByEmail();

  await vi.waitFor(() => expect(client.getQueryData(key)).toEqual(moved));
});

it("reads a reopened card's address lookup again, though its answer is fresh", async () => {
  // A teammate's archive while no card or CRM view was open reached no reader.
  const key = crmKeys.contactByEmail('team-1', contact.email).queryKey;
  client.setQueryData(key, contact);
  storage.getContactByEmail.mockResolvedValue(ok({ contact: null }));

  mountByEmail();

  await vi.waitFor(() => expect(client.getQueryData(key)).toBeNull());
});

it('reads a contact detail with an abortable request', async () => {
  storage.getContact.mockResolvedValue(ok({ ...contact, company }));
  const deps = { storage, client } as unknown as CrmRecordDependencies;
  function Probe() {
    useContactQuery(deps, () => contact.id);
    return null;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Probe />
    </QueryClientProvider>
  ));

  await vi.waitFor(() => expect(storage.getContact).toHaveBeenCalledOnce());
  expect(storage.getContact.mock.calls[0]?.[0]).toEqual({
    contactId: contact.id,
    signal: expect.any(AbortSignal),
  });
});

it('refetches a searched Team list when a rename stops matching it', async () => {
  // The search matches the name only, never the address.
  const anna = { ...contact, name: 'Anna' };
  let stored = anna;
  const listCompanyContactsPage = vi.fn(async ({ query }: { query?: string }) =>
    ok({
      contacts:
        !query || stored.name?.toLowerCase().includes(query) ? [stored] : [],
      nextCursor: null,
    })
  );
  const setContactName = vi.fn(async ({ name }: { name: string }) => {
    stored = { ...stored, name, updatedAt: '2026-10-03' };
    return ok(stored);
  });
  const deps = {
    client,
    storage: { listCompanyContactsPage, setContactName },
  } as unknown as CrmRecordDependencies;
  const { source, rename, dispose } = createRoot((dispose) => ({
    source: useCompanyContactsQuery(deps, () => ({
      companyId: 'company-1',
      archived: false,
      search: 'anna',
    })),
    rename: useSetContactNameMutation(deps),
    dispose,
  }));
  await vi.waitFor(() => expect(source.contacts).toEqual([anna]));

  await rename.mutateAsync({
    contactId: anna.id,
    companyId: anna.companyId,
    name: 'Bo',
  });
  expect(listCompanyContactsPage).toHaveBeenCalledTimes(2);
  expect(source.contacts).toEqual([]);
  // The cache dropped the renamed contact: GraphQL contact lists read again.
  const [{ where }] = refreshGraphqlLists.mock.calls[0]!;
  const visible = { literal: { hidden: false } };
  expect(where({ initial: { filters: { crmContactFilter: visible } } })).toBe(
    true
  );
  expect(where({ initial: { filters: { crmCompanyFilter: visible } } })).toBe(
    false
  );
  dispose();
});

it("shows a saved LinkedIn link on the contact's page and hover card, and nothing for a refused one", async () => {
  const detail = crmKeys.contact(contact.id).queryKey;
  const byEmail = crmKeys.contactByEmail('team-1', contact.email).queryKey;
  const other = crmKeys.contactByEmail('team-1', 'other@example.com').queryKey;
  client.setQueryData(detail, { ...contact, company, linkedinUrl: null });
  client.setQueryData(byEmail, { ...contact, linkedinUrl: null });
  client.setQueryData(other, { ...contact, id: 'contact-2' });
  const url = 'https://www.linkedin.com/in/example-person';
  type Storage = CrmRecordDependencies['storage'];
  const setContactLinkedin: Storage['setContactLinkedin'] = async ({
    url: typed,
  }) =>
    typed.includes('/company/')
      ? err([{ code: 'BAD_REQUEST', message: 'refused' }])
      : ok({ ...contact, linkedinUrl: url });
  const removeContactLinkedin = vi.fn<Storage['removeContactLinkedin']>(
    async () => ok({ ...contact, linkedinUrl: null })
  );
  const storage: Partial<Storage> = {
    setContactLinkedin,
    removeContactLinkedin,
  };
  const deps: CrmRecordDependencies = { client, storage: storage as Storage };
  const { save, dispose } = createRoot((dispose) => ({
    save: useSetContactLinkedinMutation(deps),
    dispose,
  }));

  // The server answers with the link in its one stored form.
  await save.mutateAsync({
    contactId: contact.id,
    url: 'linkedin.com/in/example-person/',
  });
  expect(client.getQueryData(detail)).toEqual({
    ...contact,
    company,
    linkedinUrl: url,
  });
  expect(client.getQueryData(byEmail)).toEqual({
    ...contact,
    linkedinUrl: url,
  });
  expect(client.getQueryData(other)).toEqual({ ...contact, id: 'contact-2' });

  await expect(
    save.mutateAsync({
      contactId: contact.id,
      url: 'linkedin.com/company/example',
    })
  ).rejects.toThrow();
  expect(client.getQueryData(detail)).toEqual({
    ...contact,
    company,
    linkedinUrl: url,
  });

  await save.mutateAsync({ contactId: contact.id, url: null });
  expect(removeContactLinkedin).toHaveBeenCalledWith({ contactId: contact.id });
  expect(client.getQueryData(detail)).toEqual({
    ...contact,
    company,
    linkedinUrl: null,
  });
  expect(client.getQueryData(byEmail)).toEqual({
    ...contact,
    linkedinUrl: null,
  });
  dispose();
});

it("shows a saved role on the contact's page and hover card, and keeps it through a refusal", async () => {
  const detail = crmKeys.contact(contact.id).queryKey;
  const byEmail = crmKeys.contactByEmail('team-1', contact.email).queryKey;
  const other = crmKeys.contactByEmail('team-1', 'other@example.com').queryKey;
  client.setQueryData(detail, { ...contact, company, role: null });
  client.setQueryData(byEmail, { ...contact, role: null });
  client.setQueryData(other, { ...contact, id: 'contact-2' });
  type Storage = CrmRecordDependencies['storage'];
  const setContactRole: Storage['setContactRole'] = async ({ role }) =>
    role.length > 100
      ? err([{ code: 'BAD_REQUEST', message: 'refused' }])
      : ok({ ...contact, role: role.trim() });
  const removeContactRole = vi.fn<Storage['removeContactRole']>(async () =>
    ok({ ...contact, role: null })
  );
  const storage: Partial<Storage> = { setContactRole, removeContactRole };
  const deps: CrmRecordDependencies = { client, storage: storage as Storage };
  const { save, dispose } = createRoot((dispose) => ({
    save: useSetContactRoleMutation(deps),
    dispose,
  }));

  // The server answers with the role as it stored it.
  await save.mutateAsync({ contactId: contact.id, role: ' Owner ' });
  expect(client.getQueryData(detail)).toEqual({
    ...contact,
    company,
    role: 'Owner',
  });
  expect(client.getQueryData(byEmail)).toEqual({ ...contact, role: 'Owner' });
  expect(client.getQueryData(other)).toEqual({ ...contact, id: 'contact-2' });

  await expect(
    save.mutateAsync({ contactId: contact.id, role: 'x'.repeat(101) })
  ).rejects.toThrow();
  expect(client.getQueryData(detail)).toEqual({
    ...contact,
    company,
    role: 'Owner',
  });

  await save.mutateAsync({ contactId: contact.id, role: null });
  expect(removeContactRole).toHaveBeenCalledWith({ contactId: contact.id });
  expect(client.getQueryData(detail)).toEqual({
    ...contact,
    company,
    role: null,
  });
  expect(client.getQueryData(byEmail)).toEqual({ ...contact, role: null });
  dispose();
});

it('keeps a saved LinkedIn link when an address lookup sent before the save answers after it', async () => {
  const detail = crmKeys.contact(contact.id).queryKey;
  const byEmail = crmKeys.contactByEmail('team-1', contact.email).queryKey;
  const url = 'https://www.linkedin.com/in/example-person';
  client.setQueryData(detail, { ...contact, company, linkedinUrl: null });
  let answerBeforeSave = () => {};
  storage.getContactByEmail
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answerBeforeSave = () =>
            resolve(ok({ contact: { ...contact, linkedinUrl: null } }));
        })
    )
    .mockResolvedValue(ok({ contact: { ...contact, linkedinUrl: url } }));
  mountByEmail();
  await vi.waitFor(() =>
    expect(storage.getContactByEmail).toHaveBeenCalledTimes(1)
  );

  type Storage = CrmRecordDependencies['storage'];
  const setContactLinkedin: Storage['setContactLinkedin'] = async () =>
    ok({ ...contact, linkedinUrl: url });
  const saving: Partial<Storage> = { setContactLinkedin };
  const deps: CrmRecordDependencies = { client, storage: saving as Storage };
  const { save, dispose } = createRoot((dispose) => ({
    save: useSetContactLinkedinMutation(deps),
    dispose,
  }));
  await save.mutateAsync({ contactId: contact.id, url });
  answerBeforeSave();

  await vi.waitFor(() =>
    expect(client.getQueryData(byEmail)).toEqual({
      ...contact,
      linkedinUrl: url,
    })
  );
  expect(client.getQueryData(detail)).toEqual({
    ...contact,
    company,
    linkedinUrl: url,
  });
  dispose();
});
