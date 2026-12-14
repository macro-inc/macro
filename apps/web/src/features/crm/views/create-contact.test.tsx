import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { type Accessor, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { layOutVirtualLists } from '../components/virtual-list-layout';
import { type CrmContext, CrmProvider } from '../context/crm-context';
import type { NewContact } from '../core/contact';
import type { RecordPrivacy } from '../core/record-privacy';
import { CreateContactModal } from './create-contact';

/** The CRM members New contact reads; reading any other fails the test. */
function crmContext(members: Partial<CrmContext>): CrmContext {
  return new Proxy(members, {
    get(target, key) {
      if (typeof key === 'symbol' || key in target)
        return Reflect.get(target, key);
      throw new Error(`New contact read CrmContext.${key}`);
    },
  }) as CrmContext;
}

function mount(
  options: {
    privateRecords?: boolean;
    phones?: boolean;
    /** Who sees each company, as its privacy read answers. */
    companies?: Record<string, RecordPrivacy>;
    /** Every company's privacy read: unanswered while undefined. */
    read?: Accessor<RecordPrivacy | 'failed' | undefined>;
  } = {}
) {
  const retry = vi.fn();
  const createContact = vi.fn(async (_input: NewContact) => ({
    id: 'jane',
  }));
  const searches: string[] = [];
  const context = crmContext({
    createContact: () => ({
      isPending: false,
      mutate: vi.fn(),
      mutateAsync: createContact,
    }),
    createCompanySuggestions: () => ({
      companies: () => [
        { id: 'acme', name: 'Acme', domains: [{ domain: 'acme.example' }] },
      ],
      query: { isLoading: false },
    }),
    // The search service finds companies beyond the ones Quick Access keeps.
    createCompanySearch: (search) => ({
      companies: () => {
        searches.push(search());
        return search().trim()
          ? [
              {
                id: 'far',
                name: 'Far Corp',
                domains: [{ domain: 'far.example' }],
              },
            ]
          : [];
      },
      isLoading: () => false,
      hasMore: () => false,
      isLoadingMore: () => false,
      loadMore: async () => {},
      error: () => undefined,
      retry: async () => {},
    }),
    isTeamAdmin: () => () => false,
    privateRecordsEnabled: () => () => options.privateRecords ?? false,
    phoneNumbers: () => ({ enabled: options.phones ?? false, loading: false }),
    createRecordPrivacy: (record, enabled) => {
      const read = () =>
        options.read ? options.read() : options.companies?.[record().id];
      return {
        failed: () => enabled() && read() === 'failed',
        answer: () => {
          const visibility = read();
          return enabled() && visibility && visibility !== 'failed'
            ? { visibility, authoring: true }
            : undefined;
        },
        retry,
      };
    },
  });
  const onCreated = vi.fn();
  render(() => (
    <CrmProvider value={context}>
      <CreateContactModal target={{}} onClose={vi.fn()} onCreated={onCreated} />
    </CrmProvider>
  ));
  return { createContact, onCreated, searches, retry };
}

beforeEach(() => {
  layOutVirtualLists();
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
  // jsdom's window never has focus; a blur in the app's window checks a field.
  vi.spyOn(document, 'hasFocus').mockReturnValue(true);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('creates a contact at a company only the server search found', async () => {
  const { createContact, onCreated, searches } = mount();
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Contact name' }),
    'Jane Roe'
  );
  await userEvent.click(
    screen.getByRole('button', { name: 'Choose a company' })
  );
  await userEvent.type(
    await screen.findByPlaceholderText('Search companies…'),
    'far'
  );
  await userEvent.click(
    await screen.findByRole('option', { name: /Far Corp/ })
  );
  expect(searches).toContain('far');
  expect(
    screen.getByRole('button', { name: 'Company: Far Corp' })
  ).toBeTruthy();

  await userEvent.click(screen.getByRole('button', { name: 'Create Contact' }));
  await waitFor(() =>
    expect(onCreated).toHaveBeenCalledExactlyOnceWith('jane')
  );
  expect(createContact).toHaveBeenCalledExactlyOnceWith({
    companyId: 'far',
    name: 'Jane Roe',
    email: undefined,
    visibility: 'team',
  });
});

it('creates a person kept to their creator, with a role, number and profile', async () => {
  const { createContact, onCreated } = mount({
    privateRecords: true,
    phones: true,
  });
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Contact name' }),
    'Jane Roe'
  );
  await userEvent.click(
    screen.getByRole('button', { name: 'Who can see this: Team' })
  );
  await userEvent.click(
    await screen.findByRole('menuitemradio', { name: 'Just me' })
  );
  expect(
    screen.getByRole('button', { name: 'Who can see this: Just me' })
  ).toBeTruthy();
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Role' }),
    'Head  of Sales '
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Phone' }),
    '2025550143'
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: 'LinkedIn' }),
    'linkedin.com/in/jane roe'
  );

  await userEvent.click(screen.getByRole('button', { name: 'Create Contact' }));
  await waitFor(() =>
    expect(onCreated).toHaveBeenCalledExactlyOnceWith('jane')
  );
  expect(createContact).toHaveBeenCalledExactlyOnceWith({
    companyId: undefined,
    name: 'Jane Roe',
    email: undefined,
    visibility: 'private',
    role: 'Head of Sales',
    linkedinUrl: 'linkedin.com/in/janeroe',
    phones: ['+12025550143'],
  });
});

it('never sends a number or profile it would refuse', async () => {
  const { createContact } = mount({ phones: true });
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Contact name' }),
    'Jane Roe'
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Phone' }),
    '202555'
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: 'LinkedIn' }),
    'example.com/jane'
  );
  await userEvent.tab();

  expect(
    screen.getByRole('textbox', { name: 'Phone' }).getAttribute('aria-invalid')
  ).toBe('true');
  expect(
    screen
      .getByRole('textbox', { name: 'LinkedIn' })
      .getAttribute('aria-invalid')
  ).toBe('true');
  const create = screen.getByRole('button', { name: 'Create Contact' });
  expect(create.hasAttribute('disabled')).toBe(true);

  await userEvent.keyboard('{Meta>}{Enter}{/Meta}');
  expect(createContact).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(
    screen.getByRole('textbox', { name: 'Phone' })
  );
});

it('keeps a person at a private company to it, whatever was chosen', async () => {
  const { createContact, onCreated } = mount({
    privateRecords: true,
    companies: { acme: 'private' },
  });
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Contact name' }),
    'Jane Roe'
  );
  await userEvent.click(
    screen.getByRole('button', { name: 'Choose a company' })
  );
  await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
  await userEvent.click(
    await screen.findByRole('button', { name: 'Who can see this: Just me' })
  );
  const team = await screen.findByRole('menuitemradio', { name: /Team/ });
  expect(team.getAttribute('aria-disabled')).toBe('true');
  await userEvent.keyboard('{Escape}');

  await userEvent.click(screen.getByRole('button', { name: 'Create Contact' }));
  await waitFor(() =>
    expect(onCreated).toHaveBeenCalledExactlyOnceWith('jane')
  );
  expect(createContact).toHaveBeenCalledExactlyOnceWith({
    companyId: 'acme',
    name: 'Jane Roe',
    email: undefined,
    visibility: 'team',
  });
});

async function pickAcme() {
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Contact name' }),
    'Jane Roe'
  );
  await userEvent.click(
    screen.getByRole('button', { name: 'Choose a company' })
  );
  await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
}

it('claims neither Team nor Just me until the company’s visibility is read', async () => {
  const [read, setRead] = createSignal<RecordPrivacy>();
  mount({ privateRecords: true, read });
  await pickAcme();

  const control = await screen.findByRole('button', {
    name: 'Loading who can see this',
  });
  expect(control.getAttribute('aria-disabled')).toBe('true');
  expect(
    screen.queryByRole('button', { name: /Who can see this:/ })
  ).toBeNull();
  await userEvent.click(control);
  expect(screen.queryByRole('menuitemradio')).toBeNull();

  setRead('private');
  await waitFor(() =>
    expect(control.getAttribute('aria-label')).toBe('Who can see this: Just me')
  );
  expect(control.hasAttribute('aria-disabled')).toBe(false);
});

it('says the company’s visibility couldn’t be read, and reads it again when pressed', async () => {
  const [read, setRead] = createSignal<RecordPrivacy | 'failed'>('failed');
  const { retry } = mount({ privateRecords: true, read });
  await pickAcme();

  const control = await screen.findByRole('button', {
    name: 'Who can see this: Couldn’t load. Try again',
  });
  expect(control.textContent).toBe('Couldn’t load. Try again');
  control.focus();
  await userEvent.keyboard('{Enter}');
  expect(retry).toHaveBeenCalledOnce();
  expect(screen.queryByRole('menuitemradio')).toBeNull();

  setRead('team');
  await waitFor(() =>
    expect(control.getAttribute('aria-label')).toBe('Who can see this: Team')
  );
  expect(document.activeElement).toBe(control);
});
