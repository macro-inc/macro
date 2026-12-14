import '../../../src/index.css';
import { CrmCreateMenu } from '@app/features/crm/components/crm-create-menu';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import {
  companyCreation,
  contactCreation,
  openCreateCompanyModal,
  openCreateContactModal,
} from '@app/features/crm/creation-adapter';
import { CreateCompanyModal } from '@app/features/crm/views/create-company';
import { CreateContactModal } from '@app/features/crm/views/create-contact';
import { UserContextProvider } from '@core/context/user';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';

const mutation = {
  isPending: false,
  mutate: () => {},
  mutateAsync: async () => ({}),
};

// Only what the create menu and its dialogs read; anything else fails loudly.
const base: Partial<CrmContext> = {
  createCompany: () => mutation,
  createContact: () => mutation,
  isTeamAdmin: () => () => true,
  // The new-record dialogs ask who sees the record and offer phone numbers.
  privateRecordsEnabled: () => () => true,
  createRecordPrivacy: () => ({
    failed: () => false,
    answer: () => undefined,
    retry: () => {},
  }),
  phoneNumbers: () => ({ enabled: true, loading: false }),
  createCompanySuggestions: () => ({
    companies: () => [],
    query: { isLoading: false },
  }),
  createCompanySearch: () => ({
    companies: () => [],
    isLoading: () => false,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    error: () => undefined,
    retry: async () => {},
  }),
};
const context = new Proxy(base, {
  get(target, prop, receiver) {
    if (Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
    throw new Error(`Unexpected CrmContext access: ${String(prop)}`);
  },
}) as CrmContext;

function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <CrmProvider value={context}>
          <div class="h-screen w-screen bg-panel p-4 text-ink">
            <CrmCreateMenu
              onCreateCompany={openCreateCompanyModal}
              onCreateContact={() => openCreateContactModal()}
            />
            <CreateCompanyModal
              open={companyCreation.open()}
              onClose={companyCreation.close}
              onCloseAutoFocus={companyCreation.returnFocus}
              onCreated={() => {}}
            />
            <CreateContactModal
              target={contactCreation.target()}
              onClose={contactCreation.close}
              onCloseAutoFocus={contactCreation.returnFocus}
              onCreated={() => {}}
            />
          </div>
        </CrmProvider>
      </UserContextProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <Fixture />, root);
