import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { CrmContact } from './core/contact';
import {
  useQuickAccessCrmCompaniesQuery,
  useQuickAccessCrmContactsQuery,
} from './crm-search';
import { createCrmUserCardActions } from './crm-user-action';

const state = vi.hoisted(() => ({
  allowed: (): boolean => true,
  companyOptions: undefined as (() => { enabled: boolean }) | undefined,
  contactOptions: undefined as (() => { enabled: boolean }) | undefined,
  lookupOptions: undefined as (() => { enabled: boolean }) | undefined,
  contact: { id: 'contact' } as Pick<
    CrmContact,
    'id' | 'linkedinUrl' | 'phones'
  >,
}));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => state.allowed(),
}));
vi.mock('@service-storage/client', () => ({ storageServiceClient: {} }));
vi.mock('@queries/soup/items', () => ({
  QUICK_ACCESS_FEED_OPTIONS: { ignoresNotifications: true },
  useSoupItemsQuery: (
    input: () => { filters?: { crmContactFilter?: unknown } | null },
    options: typeof state.companyOptions
  ) => {
    if (input().filters?.crmContactFilter) state.contactOptions = options;
    else state.companyOptions = options;
    return {
      isPending: false,
      data: {
        entities: [
          {
            id: 'company',
            type: 'crm_company',
            name: 'Company',
            hidden: false,
          },
          {
            id: 'contact',
            type: 'crm_contact',
            name: 'Contact',
            hidden: false,
          },
        ],
      },
    };
  },
}));
vi.mock('@tanstack/solid-query', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@tanstack/solid-query')>()),
  useQueryClient: () => ({}),
  queryOptions: (value: unknown) => value,
  infiniteQueryOptions: (value: unknown) => value,
  useMutation: vi.fn(),
  useQuery: (options: typeof state.lookupOptions) => {
    state.lookupOptions = options;
    return { isSuccess: true, data: state.contact };
  },
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    isSuccess: true,
    data: { team: { id: 'team' } },
  }),
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: vi.fn() }),
}));
vi.mock('@core/context/channels', () => ({
  useDmActivityByUserId: () => () => new Map(),
}));
vi.mock('@core/context/quickAccess/context', () => ({
  useQuickAccess: () => ({}),
}));

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  state.contact = { id: 'contact' };
});

it('stops company and contact suggestion queries and conceals cached rows for denied members', () => {
  createRoot((cleanup) => {
    dispose = cleanup;
    const [allowed, setAllowed] = createSignal(false);
    state.allowed = allowed;
    const companies = useQuickAccessCrmCompaniesQuery();
    const contacts = useQuickAccessCrmContactsQuery();
    expect(state.companyOptions?.().enabled).toBe(false);
    expect(state.contactOptions?.().enabled).toBe(false);
    expect(companies.companies()).toEqual([]);
    expect(contacts.contacts()).toEqual([]);
    setAllowed(true);
    expect(companies.companies()).toHaveLength(1);
    expect(contacts.contacts()).toHaveLength(1);
    setAllowed(false);
    expect(companies.companies()).toEqual([]);
    expect(contacts.contacts()).toEqual([]);
  });
});

it('removes the user-card action and disables its contact lookup on live denial', () => {
  createRoot((cleanup) => {
    dispose = cleanup;
    const [allowed, setAllowed] = createSignal(true);
    state.allowed = allowed;
    const actions = createCrmUserCardActions(
      () => 'person@example.com',
      () => ({ enabled: false })
    );
    const ids = () => actions().map((action) => action.id);
    expect(ids()).toEqual(['open-contact']);
    expect(state.lookupOptions?.().enabled).toBe(true);
    setAllowed(false);
    expect(ids()).toEqual([]);
    expect(state.lookupOptions?.().enabled).toBe(false);
    setAllowed(true);
    expect(ids()).toEqual(['open-contact']);
  });
});

it('offers Open LinkedIn after Open contact only for a contact with a profile the member can open', () => {
  createRoot((cleanup) => {
    dispose = cleanup;
    const [allowed, setAllowed] = createSignal(true);
    state.allowed = allowed;
    state.contact = {
      id: 'contact',
      linkedinUrl: 'https://www.linkedin.com/in/example-person',
    };
    const actions = createCrmUserCardActions(
      () => 'person@example.com',
      () => ({ enabled: false })
    );
    const ids = () => actions().map((action) => action.id);
    expect(ids()).toEqual(['open-contact', 'open-linkedin']);
    setAllowed(false);
    expect(ids()).toEqual([]);
  });
  dispose?.();
  createRoot((cleanup) => {
    dispose = cleanup;
    state.allowed = () => true;
    state.contact = { id: 'contact', linkedinUrl: null };
    const actions = createCrmUserCardActions(
      () => 'person@example.com',
      () => ({ enabled: false })
    );
    expect(actions().map((action) => action.id)).toEqual(['open-contact']);
  });
});

it('keeps calling actions behind both live rollout and CRM access', () => {
  createRoot((cleanup) => {
    dispose = cleanup;
    const [allowed, setAllowed] = createSignal(true);
    const [enabled, setEnabled] = createSignal(false);
    state.allowed = allowed;
    state.contact = {
      id: 'contact',
      phones: [{ phone: '+12025550143', formatted: '+1 202-555-0143' }],
    };
    const actions = createCrmUserCardActions(
      () => 'person@example.com',
      () => ({ enabled: enabled() })
    );
    const ids = () => actions().map((action) => action.id);
    expect(ids()).toEqual(['open-contact']);
    setEnabled(true);
    expect(ids()).toEqual(['open-contact', 'call-1']);
    setAllowed(false);
    expect(ids()).toEqual([]);
    setAllowed(true);
    expect(ids()).toEqual(['open-contact', 'call-1']);
    setEnabled(false);
    expect(ids()).toEqual(['open-contact']);
  });
});

it('formats non-US phone numbers for calling actions when the server sends raw E.164', async () => {
  vi.resetModules();
  const { createCrmUserCardActions: createFreshUserCardActions } = await import(
    './crm-user-action'
  );
  const ru843 = ['+', '7', '843', '2345678'].join('');
  const gbMobile = ['+', '44', '7400', '123456'].join('');
  const expectedRu = ['Call', '+7', '843', '234', '56', '78'].join(' ');
  const expectedGb = ['Call', '+44', '7400', '123456'].join(' ');

  let labels: (() => string[]) | undefined;
  createRoot((cleanup) => {
    dispose = cleanup;
    state.allowed = () => true;
    state.contact = {
      id: 'contact',
      phones: [
        { phone: ru843, formatted: ru843 },
        { phone: gbMobile, formatted: gbMobile },
      ],
    };
    const actions = createFreshUserCardActions(
      () => 'person@example.com',
      () => ({ enabled: true })
    );
    labels = () =>
      actions()
        .filter((action) => action.id.startsWith('call-'))
        .map((action) => action.label);
    expect(labels()).toEqual([`Call ${ru843}`, `Call ${gbMobile}`]);
  });

  await vi.waitFor(() => {
    expect(labels?.()).toEqual([expectedRu, expectedGb]);
  });
});
