import '../../../src/index.css';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type { CrmCompany } from '@app/features/crm/core/company';
import type { CrmContact } from '@app/features/crm/core/contact';
import type {
  CompanySection,
  ContactSection,
} from '@app/features/crm/core/record';
import {
  createRecordBackAction,
  type RecordBackHandle,
} from '@app/features/crm/crm-record-block';
import { Company } from '@app/features/crm/views/company-detail';
import { Contact } from '@app/features/crm/views/contact-detail';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import {
  createParamsState,
  ParamsProvider,
} from '@core/component/ParamsProvider';
import { UserContextProvider } from '@core/context/user';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { DEFAULT_THEMES } from '@theme/constants';
import { applyTheme } from '@theme/utils/themeUtils';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';

type RecordKind = 'company' | 'contact';
type QueryPhase = 'pending' | 'error' | 'loaded' | 'refetch-error';

const SAMPLE_COMPANY: CrmCompany = {
  id: 'company-1',
  type: 'crm_company',
  name: 'Example Co',
  ownerId: 'user-1',
  teamId: 'team-1',
  hidden: false,
  domains: [{ id: 'domain-1', companyId: 'company-1', domain: 'example.test' }],
  updatedAt: '2026-12-08T12:00:00Z',
};

const SAMPLE_CONTACT: CrmContact = {
  id: 'contact-1',
  companyId: 'company-1',
  name: 'Example Contact',
  email: 'contact@example.test',
  hidden: false,
  createdAt: '2026-12-08T12:00:00Z',
  updatedAt: '2026-12-08T12:00:00Z',
  firstInteraction: '2026-12-08T12:00:00Z',
  lastInteraction: '2026-12-08T12:00:00Z',
};

const emptyList = {
  isPending: false,
  isEnabled: true,
  isLoading: false,
  data: { entities: [] },
  hasNextPage: false,
  isFetchingNextPage: false,
  isError: false,
  isFetchNextPageError: false,
  fetchNextPage: async () => undefined,
  refetch: async () => undefined,
};

const noopMutation = {
  isPending: false,
  mutate: () => undefined,
  mutateAsync: async () => undefined,
};

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});

function CrmRecordUnavailableFixture() {
  const queryParams = new URLSearchParams(window.location.search);
  const initialRecord: RecordKind =
    queryParams.get('record') === 'contact' ? 'contact' : 'company';
  const initialHistory = queryParams.get('history') === '1';
  const initialPhase: QueryPhase =
    queryParams.get('phase') === 'error' ? 'error' : 'pending';

  const [record] = createSignal<RecordKind>(initialRecord);
  const [phase, setPhase] = createSignal<QueryPhase>(initialPhase);
  const [section, setSection] = createSignal<CompanySection | ContactSection>(
    'overview'
  );
  const [hasHistory] = createSignal(initialHistory);
  const [refetchCount, setRefetchCount] = createSignal(0);
  const [recoverOnRetry, setRecoverOnRetry] = createSignal(false);
  const [backLog, setBackLog] = createSignal<string[]>([]);

  const backHandle: RecordBackHandle = {
    canGoBack: () => hasHistory(),
    goBack: () => setBackLog((prev) => [...prev, 'goBack']),
    replace: ({ next, mergeHistory }) => {
      const search =
        next.entryMetadata &&
        typeof next.entryMetadata === 'object' &&
        'search' in next.entryMetadata
          ? next.entryMetadata.search
          : undefined;
      const tab =
        search &&
        typeof search === 'object' &&
        'crm' in search &&
        search.crm &&
        typeof search.crm === 'object' &&
        'tab' in search.crm &&
        Array.isArray(search.crm.tab)
          ? search.crm.tab[0]
          : 'active';
      setBackLog((prev) => [
        ...prev,
        `replace:${next.id}:${tab}:${String(Boolean(mergeHistory))}`,
      ]);
    },
  };

  const back = createRecordBackAction(backHandle, initialRecord);

  const refetch = async () => {
    setRefetchCount((count) => count + 1);
    if (recoverOnRetry()) setPhase('loaded');
  };

  const baseContext: Partial<CrmContext> = {
    canAccess: () => true,
    phoneNumbers: () => ({ enabled: false, loading: false }),
    accessState: () => 'allowed',
    retryAccess: async () => undefined,
    listsEnabled: () => () => false,
    userId: () => undefined,
    isTeamAdmin: () => () => false,
    registerTaskComposerRecord: () => () => undefined,
    createCapabilities: () => ({
      role: () => 'member',
      permissions: () => ({
        editStages: 'admin',
        moveClosedDeals: 'admin',
        deleteRecords: 'admin',
      }),
      isLoading: () => false,
      canEditCrm: () => false,
      canEditStages: () => false,
      canMoveClosedDeals: () => false,
      canDeleteRecords: () => false,
    }),
    createCompanySource: () => ({
      company: () =>
        phase() === 'loaded' || phase() === 'refetch-error'
          ? SAMPLE_COMPANY
          : undefined,
      query: {
        get data() {
          return phase() === 'loaded' || phase() === 'refetch-error'
            ? SAMPLE_COMPANY
            : undefined;
        },
        get isPending() {
          return phase() === 'pending';
        },
        get isSuccess() {
          return phase() === 'loaded';
        },
        get isLoading() {
          return phase() === 'pending';
        },
        get isError() {
          return phase() === 'error' || phase() === 'refetch-error';
        },
        refetch,
      },
    }),
    createContactSource: () => ({
      get data() {
        return phase() === 'loaded' || phase() === 'refetch-error'
          ? SAMPLE_CONTACT
          : undefined;
      },
      get isPending() {
        return phase() === 'pending';
      },
      get isSuccess() {
        return phase() === 'loaded';
      },
      get isLoading() {
        return phase() === 'pending';
      },
      get isError() {
        return phase() === 'error' || phase() === 'refetch-error';
      },
      refetch,
    }),
    createCompanyContactsSource: () => ({
      contacts: [],
      loadedSearch: '',
      isPending: false,
      isSearching: false,
      isError: false,
      hasNextPage: false,
      isFetchingNextPage: false,
      isFetchNextPageError: false,
      fetchNextPage: async () => undefined,
      refetch: async () => undefined,
    }),
    createCompanyEmails: () => emptyList,
    createContactEmails: () => emptyList,
    createRecordFiles: () => emptyList,
    createRecordCalls: () => emptyList,
    createRecordReferences: () => emptyList,
    createPipelineEntriesLoading: () => () => false,
    createAddToPipeline: () => ({
      pipelines: () => [],
      loading: () => false,
      error: () => false,
      retry: async () => undefined,
      entries: () => [],
      createSchema: () => ({
        columns: () => undefined,
        requirements: () => undefined,
        loading: () => false,
        error: () => false,
      }),
      addRow: async () => ({ kind: 'added' }),
      cells: {
        renderTextEditor: () => null,
        renderTextValue: () => null,
        renderLinkValue: () => null,
        renderMentionPicker: () => null,
        renderMentionValue: () => null,
      },
    }),
    PipelineEntries: () => null,
    RecordActivity: () => null,
    RecordTasks: () => null,
    RecordProjects: () => null,
    ShareRecord: () => null,
    createContactPhoto: () => () => undefined,
    contactInitials: (name, email) => (name || email || '?').slice(0, 1),
    openBlockedDomains: () => undefined,
    openEmailComposer: () => undefined,
    openTaskComposer: () => undefined,
    openRecordChat: () => undefined,
    feedback: { success: () => undefined, failure: () => undefined },
    createNavigation: () => ({
      splitId: undefined,
      openWithSplit: () => undefined,
      showCompanies: () => undefined,
      openEntity: () => undefined,
    }),
    renameCompany: () => noopMutation,
    changeCompanyLogo: () => noopMutation,
    chooseCompanyLogo: () => undefined,
    renameContact: () => noopMutation,
    editContactEmail: () => ({
      isPending: false,
      mutate: () => undefined,
      mutateAsync: async () => SAMPLE_CONTACT,
    }),
    editContactCompany: () => ({
      isPending: false,
      mutate: () => undefined,
      mutateAsync: async () => SAMPLE_CONTACT,
    }),
    editContactPhones: () => ({
      isPending: false,
      mutate: () => undefined,
      mutateAsync: async () => SAMPLE_CONTACT,
    }),
    editContactLinkedin: () => ({
      isPending: false,
      mutate: () => undefined,
      mutateAsync: async () => SAMPLE_CONTACT,
    }),
    editCompanyDomain: () => noopMutation,
    hideCompany: () => noopMutation,
    hideContact: () => noopMutation,
  };

  const crmContext = new Proxy(baseContext, {
    get(target, prop, receiver) {
      if (Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
      throw new Error(`Unexpected CrmContext access: ${String(prop)}`);
    },
  }) as CrmContext;

  const params = createParamsState();

  return (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <UserContextProvider>
            <ParamsProvider state={params}>
              <CrmProvider value={crmContext}>
                <div
                  class="relative h-screen w-screen bg-panel text-ink"
                  style={{
                    '--mobile-content-inset-top': '56px',
                    '--mobile-content-inset-bottom': '64px',
                  }}
                >
                  <div class="fixed inset-x-0 top-0 z-50 flex gap-1 p-1 text-xs">
                    <button type="button" onClick={() => setPhase('error')}>
                      Fail read
                    </button>
                    <button
                      type="button"
                      onClick={() => setRecoverOnRetry(true)}
                    >
                      Allow retry recovery
                    </button>
                    <button
                      type="button"
                      onClick={() => setPhase('refetch-error')}
                    >
                      Fail refetch
                    </button>
                    <button type="button" onClick={() => setSection('tasks')}>
                      Switch to tasks
                    </button>
                    <button
                      type="button"
                      onClick={() => setSection('overview')}
                    >
                      Switch to overview
                    </button>
                  </div>
                  <output data-testid="refetch-count" class="sr-only">
                    {refetchCount()}
                  </output>
                  <output data-testid="back-log" class="sr-only">
                    {backLog().join('|')}
                  </output>
                  <Show
                    when={record() === 'contact'}
                    fallback={
                      <Company
                        companyId={SAMPLE_COMPANY.id}
                        section={section() as CompanySection}
                        headerToggle={false}
                        onBack={back.goBack}
                        backLabel={back.label()}
                      />
                    }
                  >
                    <Contact
                      contactId={SAMPLE_CONTACT.id}
                      section={
                        section() === 'team'
                          ? 'overview'
                          : (section() as ContactSection)
                      }
                      headerToggle={false}
                      onBack={back.goBack}
                      backLabel={back.label()}
                    />
                  </Show>
                </div>
              </CrmProvider>
            </ParamsProvider>
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) {
  document.documentElement.setAttribute('data-touch-device', 'true');
  const darkTheme =
    DEFAULT_THEMES.find((theme) => theme.mode === 'dark') ?? DEFAULT_THEMES[0];
  applyTheme(darkTheme.id);
  render(
    () => (
      <MemoryRouter>
        <Route path="*" component={CrmRecordUnavailableFixture} />
      </MemoryRouter>
    ),
    root
  );
}
