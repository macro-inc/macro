import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { layOutVirtualLists } from '../components/virtual-list-layout';
import { type CrmContext, CrmProvider } from '../context/crm-context';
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

function mount() {
  const createContact = vi.fn(
    async (_input: { companyId?: string; name: string; email?: string }) => ({
      id: 'jane',
    })
  );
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
  });
  const onCreated = vi.fn();
  render(() => (
    <CrmProvider value={context}>
      <CreateContactModal target={{}} onClose={vi.fn()} onCreated={onCreated} />
    </CrmProvider>
  ));
  return { createContact, onCreated, searches };
}

beforeEach(() => {
  layOutVirtualLists();
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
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
    await screen.findByPlaceholderText('Search companies...'),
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
  });
});
