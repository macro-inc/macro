import { ThrownResultError } from '@core/util/result';
import type { EntityData } from '@entity';
import type { storageServiceClient as Storage } from '@service-storage/client';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import {
  keepPreviousData,
  QueryClient,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { type Accessor, createSignal } from 'solid-js';
import type { TaskCreateOptions } from '../../../tasks-view/types';
import type { CrmShareRecord } from '../../context/crm-context';
import type {
  CompanyContactsFilter,
  ItemListSource,
} from '../../context/crm-sources';
import {
  useCompanyQuery,
  useEditCompanyDomainMutation,
  useSetCompanyHiddenMutation,
  useSetCompanyNameMutation,
  useSetEmailSyncMutation,
} from '../../queries/companies';
import { useCompanyContactsQuery } from '../../queries/company-contacts';
import {
  useSetContactCompanyMutation,
  useSetContactEmailMutation,
} from '../../queries/contact-edit';
import {
  useContactQuery,
  useSetContactHiddenMutation,
  useSetContactLinkedinMutation,
  useSetContactNameMutation,
  useSetContactPhonesMutation,
} from '../../queries/contacts';
import { companyContactsPage } from '../company-contacts-page';
import {
  type OpenedAction,
  opened,
  recordOpened,
  ShareStandIn,
} from './record-actions-preview';

export const NIL_UUID = '00000000-0000-0000-0000-000000000000';
export const analytics = { track() {} };
export async function invalidateCachedCrmContacts() {}
// The company picker's server search answers with nothing, so the fixture's
// own companies are all it lists and no request leaves the page.
export const searchClient = {
  async search() {
    return ok({ results: [], next_cursor: null });
  },
};
export async function fetchCrmContacts() {
  return { contacts: [], nextCursor: null };
}
// This fixture verifies REST/UI integration; normalized-cache fencing has separate exchange tests.
export const prepareCrmVisibilityWrite = () => ({
  isCurrent: () => true,
  async commit() {
    if (!holdRefresh) return;
    holdRefresh = false;
    await new Promise<void>((resolve) => {
      release = resolve;
    });
  },
  async invalidate() {},
});
export const prepareCrmContactEdit = prepareCrmVisibilityWrite;
export const client = new QueryClient({
  defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
});
export const [selectedContact, selectContact] = createSignal('contact-1');
export const [role, setRole] = createSignal('admin');
export const [writes, setWrites] = createSignal(0);
export const [message, setMessage] = createSignal('');
const said: string[] = [];
function say(text: string) {
  said.push(text);
  setMessage(text);
}
let failNext = false;
let release: (() => void) | undefined;
let hold = false;
// The refresh after a save, which keeps the change pending once it has landed.
let holdRefresh = false;
const params = new URLSearchParams(location.search);
let company: CrmCompanyResponse = {
  id: 'company-1',
  name: params.get('companyName') ?? 'Example company',
  teamId: 'team-1',
  hidden: params.has('companyArchived'),
  // `syncOff` is a live company with sync off, as a company restore leaves it.
  emailSync: !params.has('companyArchived') && !params.has('syncOff'),
  // `domains=a,b` lists them in that order; `domains=` gives none.
  domains: (params.get('domains')?.split(',') ?? ['example.com'])
    .filter(Boolean)
    .map((domain, index) => ({
      id: `domain-${index + 1}`,
      companyId: 'company-1',
      domain,
      createdAt: '2026-10-15',
    })),
  createdAt: '2026-10-15',
  updatedAt: '2026-10-15',
  contacts: [],
};
const PERSONAL_DOMAIN = 'example.net';
// `independent` is a business address away from the company's domain.
const domain = params.has('personal')
  ? PERSONAL_DOMAIN
  : params.has('independent')
    ? 'example.org'
    : 'example.com';
const isPersonal = (email: string | null | undefined) =>
  !!email?.endsWith(`@${PERSONAL_DOMAIN}`);
/** The identity fields the server derives from a contact's addresses. */
function identity(
  emails: string[],
  companyId: string | null | undefined
): Pick<
  CrmContactResponse,
  | 'email'
  | 'emails'
  | 'personalEmail'
  | 'companyId'
  | 'companyDomain'
  | 'companyDomainEmails'
> {
  const companyDomainEmails = companyId
    ? emails.filter((email) => email.endsWith('@example.com'))
    : [];
  return {
    email: emails[0] ?? null,
    emails,
    personalEmail: isPersonal(emails[0]),
    companyId: companyId ?? null,
    companyDomain: companyDomainEmails.length > 0,
    companyDomainEmails,
  };
}
let contacts: CrmContactResponse[] = ['Example person', 'Second person'].map(
  (name, index) => {
    const emails = params.has('empty')
      ? []
      : [
          `person${index + 1}@${domain}`,
          ...(params.has('several') && index === 0
            ? [
                `person1@${PERSONAL_DOMAIN}`,
                params.has('long')
                  ? 'person1.with.a.much.longer.mailbox.name@example.org'
                  : 'person1.alt@example.org',
              ].filter((email) => email !== `person1@${domain}`)
            : []),
        ];
    const full = identity(
      emails,
      params.has('empty') || params.has('unlinked') ? null : company.id
    );
    return {
      id: `contact-${index + 1}`,
      name,
      // `legacy` stands in for a server that predates the address list.
      ...(params.has('legacy')
        ? {
            email: full.email,
            companyId: full.companyId,
            personalEmail: full.personalEmail,
          }
        : full),
      // A server that predates the field omits it.
      ...(params.has('legacy')
        ? {}
        : {
            phones: [],
            linkedinUrl:
              params.has('linkedin') && index === 0
                ? 'https://www.linkedin.com/in/example-person'
                : null,
          }),
      hidden:
        params.has('legacyParent') && index === 0
          ? false
          : company.hidden || index === 1 || params.has('archived'),
      createdAt: '2026-10-15',
      updatedAt: '2026-10-15',
      firstInteraction: '2026-10-15',
      lastInteraction: '2026-10-15',
    };
  }
);
/** Apply a committed identity change to one contact and return its response. */
function commit(
  contactId: string,
  change: (contact: CrmContactResponse) => {
    emails: string[];
    companyId: string | null | undefined;
  }
) {
  contacts = contacts.map((contact) => {
    if (contact.id !== contactId) return contact;
    const next = change(contact);
    const full = identity(next.emails, next.companyId);
    return {
      ...contact,
      ...(params.has('legacy')
        ? {
            email: full.email,
            companyId: full.companyId,
            personalEmail: full.personalEmail,
          }
        : full),
      updatedAt: new Date().toISOString(),
    };
  });
  return ok({ ...contacts.find((contact) => contact.id === contactId)! });
}
function setLinkedin(contactId: string, linkedinUrl: string | null) {
  contacts = contacts.map((contact) =>
    contact.id === contactId
      ? { ...contact, linkedinUrl, updatedAt: new Date().toISOString() }
      : contact
  );
  return ok({ ...contacts.find((contact) => contact.id === contactId)! });
}
const held = (contact: CrmContactResponse) =>
  contact.emails ?? (contact.email ? [contact.email] : []);
const takenByAnother = (contactId: string, email: string) =>
  contacts.some(
    (contact) => contact.id !== contactId && held(contact).includes(email)
  );
async function save() {
  setWrites((value) => value + 1);
  if (hold)
    await new Promise<void>((resolve) => {
      release = resolve;
    });
  hold = false;
  if (failNext || role() === 'member') {
    failNext = false;
    return false;
  }
  return true;
}
function companyNamed(companyId: string): CrmCompanyResponse {
  return companyId === 'company-2'
    ? { ...company, id: companyId, name: 'Second company' }
    : company;
}
export const storageServiceClient = {
  async getCompany({ companyId, includeContacts = true }) {
    const selected = companyNamed(companyId);
    return ok({
      ...selected,
      contacts: includeContacts
        ? contacts
            .filter((contact) => contact.companyId === companyId)
            .map((contact) => ({ ...contact }))
        : [],
    });
  },
  async listCompanyContactsPage({ companyId, ...params }) {
    return ok(
      companyContactsPage(
        contacts,
        companyNamed(companyId),
        role() !== 'member',
        params
      )
    );
  },
  async getContact({ contactId }) {
    return ok({ ...contacts.find((contact) => contact.id === contactId)! });
  },
  async setContactEmail({ contactId, email }) {
    const address = email.trim().toLowerCase();
    if (!(await save()) || takenByAnother(contactId, address))
      return err([{ code: 'CONFLICT', message: 'Save rejected' }]);
    return commit(contactId, (contact) => ({
      emails: [address, ...held(contact).filter((other) => other !== address)],
      companyId: contact.companyId,
    }));
  },
  async addContactEmail({ contactId, email }) {
    const address = email.trim().toLowerCase();
    // A server that predates the address list has no such route.
    if (params.has('legacy'))
      return err([{ code: 'NOT_FOUND', message: 'No route' }]);
    if (!(await save()) || takenByAnother(contactId, address))
      return err([{ code: 'CONFLICT', message: 'Save rejected' }]);
    return commit(contactId, (contact) => ({
      emails: [...held(contact).filter((other) => other !== address), address],
      companyId: contact.companyId,
    }));
  },
  async removeContactEmail({ contactId, email }) {
    const current = contacts.find((contact) => contact.id === contactId);
    if (!(await save()) || current?.companyDomainEmails?.join() === email)
      return err([{ code: 'BAD_REQUEST', message: 'Save rejected' }]);
    return commit(contactId, (contact) => ({
      emails: held(contact).filter((other) => other !== email),
      companyId: contact.companyId,
    }));
  },
  async setContactCompany({ contactId, companyId }) {
    if (!(await save()))
      return err([{ code: 'FORBIDDEN', message: 'Save rejected' }]);
    return commit(contactId, (contact) => ({
      emails: held(contact),
      companyId,
    }));
  },
  async unlinkContactCompany({ contactId }) {
    const current = contacts.find((contact) => contact.id === contactId);
    if (!(await save()) || current?.companyDomain)
      return err([{ code: 'BAD_REQUEST', message: 'Save rejected' }]);
    return commit(contactId, (contact) => ({
      emails: held(contact),
      companyId: null,
    }));
  },
  async setContactHidden({ contactId, hidden }) {
    if (!(await save()))
      return err([{ code: 'FORBIDDEN', message: 'Save rejected' }]);
    contacts = contacts.map((contact) =>
      contact.id === contactId ? { ...contact, hidden } : contact
    );
    return ok(undefined);
  },
  async setCompanyHidden({ hidden }) {
    if (!(await save()))
      return err([{ code: 'FORBIDDEN', message: 'Save rejected' }]);
    company = {
      ...company,
      hidden,
      emailSync: !hidden && !params.has('teamBlocked'),
    };
    contacts = contacts.map((contact) => ({ ...contact, hidden }));
    return ok(undefined);
  },
  async setContactName({ contactId, name }) {
    contacts = contacts.map((contact) =>
      contact.id === contactId ? { ...contact, name } : contact
    );
    return ok(undefined);
  },
  async setEmailSync({ emailSync }) {
    company = { ...company, emailSync };
    return ok(undefined);
  },
  // Stores a profile link in the server's one form, refusing anything else.
  async setContactPhones({ contactId, phones }) {
    const normalized = phones.map((phone) => phone.replace(/[ ()-]/g, ''));
    if (
      !(await save()) ||
      normalized.some((phone) => !/^\+[1-9][0-9]{6,14}$/.test(phone))
    )
      return err([{ code: 'BAD_REQUEST', message: 'Save rejected' }]);
    contacts = contacts.map((contact) =>
      contact.id === contactId
        ? {
            ...contact,
            phones: [...new Set(normalized)].map((phone) => ({
              phone,
              formatted: phone.replace(
                /^\+1(\d{3})(\d{3})(\d{4})$/,
                '+1 $1-$2-$3'
              ),
            })),
          }
        : contact
    );
    return ok(contacts.find((contact) => contact.id === contactId)!);
  },
  async setContactLinkedin({ contactId, url }) {
    const slug = url
      .trim()
      .match(
        /^(?:https?:\/\/)?(?:[a-z]+\.)?linkedin\.com\/in\/([^/?#]+)/i
      )?.[1];
    if (!(await save()) || !slug)
      return err([{ code: 'BAD_REQUEST', message: 'Save rejected' }]);
    return setLinkedin(contactId, `https://www.linkedin.com/in/${slug}`);
  },
  async removeContactLinkedin({ contactId }) {
    if (!(await save()))
      return err([{ code: 'FORBIDDEN', message: 'Save rejected' }]);
    return setLinkedin(contactId, null);
  },
} satisfies Pick<
  typeof Storage,
  | 'setContactEmail'
  | 'addContactEmail'
  | 'removeContactEmail'
  | 'setContactCompany'
  | 'unlinkContactCompany'
  | 'getCompany'
  | 'listCompanyContactsPage'
  | 'getContact'
  | 'setCompanyHidden'
  | 'setContactHidden'
  | 'setContactName'
  | 'setEmailSync'
  | 'setContactLinkedin'
  | 'setContactPhones'
  | 'removeContactLinkedin'
>;

const writeOutcome = {
  effectsResolved: true,
  cacheRevalidates: false,
  listsReadAgain: false,
};

export async function editGraphqlCrmCompanyDomain({
  change,
  domain,
}: {
  change: 'ADD' | 'REMOVE';
  domain: string;
}) {
  if (change === 'ADD') {
    const added = domain.trim().toLowerCase();
    // Another company of the team already has this one.
    if (added === 'example.net')
      throw new ThrownResultError([
        { code: 'CONFLICT', message: 'Second company' },
      ]);
    if (!(await save()))
      throw new ThrownResultError([
        { code: 'BAD_REQUEST', message: 'Save rejected' },
      ]);
    if (!company.domains.some((held) => held.domain === added))
      company = {
        ...company,
        domains: [
          ...company.domains,
          {
            id: `domain-${company.domains.length + 1}`,
            companyId: company.id,
            domain: added,
            createdAt: '2026-11-23',
          },
        ],
      };
  } else {
    // The company is named after its primary domain.
    if (company.domains[0]?.domain === domain)
      throw new ThrownResultError([
        { code: 'BAD_REQUEST', message: 'Save rejected' },
      ]);
    if (!(await save()))
      throw new ThrownResultError([
        { code: 'FORBIDDEN', message: 'Save rejected' },
      ]);
    company = {
      ...company,
      domains: company.domains.filter((held) => held.domain !== domain),
    };
  }
  return {
    ...writeOutcome,
    payload: { companyId: company.id, domains: company.domains },
  };
}

export async function renameGraphqlCrmCompany({ name }: { name: string }) {
  company = { ...company, name };
  return { ...writeOutcome, payload: undefined };
}

const deps = {
  client,
  storage: storageServiceClient as unknown as typeof Storage,
  hasLiveCache: () => false,
};
let emailReads = 0;
/**
 * The team's mail with a record, as the server answers it: an archived
 * person's addresses are refused, and an archived company's threads left out.
 */
function recordEmailsOptions(kind: 'contact' | 'company', values: string[]) {
  return queryOptions({
    queryKey: ['crm-preview-emails', kind, values],
    queryFn: async (): Promise<EntityData[]> => {
      emailReads += 1;
      const holder = contacts.find((contact) =>
        held(contact).some((email) => values.includes(email))
      );
      const companyServed = !company.hidden && !!company.emailSync;
      if (kind === 'company') return companyServed ? values.map(thread) : [];
      if (
        !holder ||
        holder.hidden ||
        (holder.companyId === company.id && !companyServed)
      )
        throw new Error('CRM address not permitted');
      return values.map(thread);
    },
    enabled: values.length > 0,
    // As the GraphQL Soup list does, the last input's rows stay until the
    // next input's page arrives, which a disabled read never does.
    placeholderData: keepPreviousData,
  });
}
const thread = (value: string, index: number): EntityData => ({
  type: 'email',
  id: `email-${index + 1}`,
  name: `Thread with ${value}`,
  ownerId: '',
  updatedAt: '2026-10-15T12:00:00Z',
  isRead: true,
  isDraft: false,
  isImportant: false,
  done: false,
});
function useRecordEmails(
  kind: 'contact' | 'company',
  values: Accessor<string[]>
): ItemListSource {
  const query = useQuery(() => recordEmailsOptions(kind, values()));
  return {
    get isPending() {
      return query.isPending;
    },
    get isEnabled() {
      return values().length > 0;
    },
    get isLoading() {
      return query.isLoading;
    },
    get data() {
      return query.isSuccess ? { entities: query.data } : undefined;
    },
    hasNextPage: false,
    isFetchingNextPage: false,
    get isError() {
      return query.isError;
    },
    isFetchNextPageError: false,
    fetchNextPage: async () => undefined,
    refetch: () => query.refetch(),
  };
}
const references: EntityData[] = ['Kickoff notes', 'Pricing review'].map(
  (name, index) => ({
    type: 'document',
    id: `reference-${index + 1}`,
    name,
    fileType: 'md',
    ownerId: '',
    updatedAt: '2026-10-15T12:00:00Z',
  })
);
export const useCrmContext = () => ({
  userId: () => 'user-1',
  isTeamAdmin: () => () => role() !== 'member',
  createCompanySource: (id: Accessor<string>) => useCompanyQuery(deps, id),
  createCompanyContactsSource: (
    filter: Accessor<CompanyContactsFilter | undefined>
  ) => useCompanyContactsQuery(deps, filter),
  createContactSource: (id: Accessor<string>) => useContactQuery(deps, id),
  createContactEmails: (emails: Accessor<string[]>) =>
    useRecordEmails('contact', emails),
  createCompanyEmails: (domains: Accessor<string[]>) =>
    useRecordEmails('company', domains),
  hideCompany: () => useSetCompanyHiddenMutation(deps),
  hideContact: () => useSetContactHiddenMutation(deps),
  renameCompany: () => useSetCompanyNameMutation(deps),
  renameContact: () => useSetContactNameMutation(deps),
  editContactEmail: () => useSetContactEmailMutation(deps),
  editContactCompany: () => useSetContactCompanyMutation(deps),
  editContactLinkedin: () => useSetContactLinkedinMutation(deps),
  editContactPhones: () => useSetContactPhonesMutation(deps),
  editCompanyDomain: () => useEditCompanyDomainMutation(deps),
  setEmailSync: () => useSetEmailSyncMutation(deps),
  createRecordReferences: (): ItemListSource => ({
    isPending: false,
    isEnabled: true,
    isLoading: false,
    data: { entities: params.has('refs') ? references : [] },
    hasNextPage: false,
    isFetchingNextPage: false,
    isError: false,
    isFetchNextPageError: false,
    fetchNextPage: async () => undefined,
    refetch: async () => undefined,
  }),
  createNavigation: () => ({
    openWithSplit(target: { id: string }) {
      location.search = `?kind=company&companyArchived&opened=${target.id}`;
    },
  }),
  copyRecordLink: async () => true,
  contactInitials: (name: string) =>
    name
      .split(' ')
      .map((part) => part[0])
      .join(''),
  feedback: { success: say, failure: say },
  openCreateContact() {},
  openEmailComposer(recipient?: string | readonly string[]) {
    const recipients = typeof recipient === 'string' ? [recipient] : recipient;
    recordOpened({ action: 'email', recipients: [...(recipients ?? [])] });
  },
  openTaskComposer(options?: TaskCreateOptions) {
    const context = options?.composerContext;
    const values = Object.values(context?.initialPropertyValues ?? {});
    recordOpened({
      action: 'task',
      key: context?.key ?? '',
      references: values.flatMap((value) =>
        value.valueType === 'ENTITY'
          ? (value.refs ?? []).map((ref) => ref.entity_id)
          : []
      ),
    });
  },
  openRecordChat(record: CrmShareRecord) {
    recordOpened({ action: 'chat', ...record });
  },
  ShareRecord: ShareStandIn,
});
Object.assign(window, {
  archiveFixture: {
    failNext() {
      failNext = true;
    },
    holdNext() {
      hold = true;
    },
    holdRefresh() {
      holdRefresh = true;
    },
    release() {
      release?.();
    },
    setRole,
    selectContact,
    writes,
    emailReads: () => emailReads,
    said: () => [...said],
    opened,
    snapshot: () => ({ company, contacts }),
  },
});

// Pipelines are off here, so the headers never render this.
export const AddToPipeline = () => null;

export const useFeatureFlag = () => () => ({ enabled: true, loading: false });

// Quick Access inputs the CRM search builds at import; nothing here reads them.
export const defineQueryFilters = () => ({});
export const soupInputFromQuery = () => ({ initial: {} });

declare global {
  interface Window {
    archiveFixture: {
      failNext(): void;
      holdNext(): void;
      holdRefresh(): void;
      release(): void;
      setRole(value: string): void;
      selectContact(value: string): void;
      writes(): number;
      emailReads(): number;
      said(): string[];
      opened(): OpenedAction[];
      snapshot(): {
        company: CrmCompanyResponse;
        contacts: CrmContactResponse[];
      };
    };
  }
}

export { DEFAULT_ITEM_TYPE } from '@service-storage/itemType';
