import '../../../src/index.css';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type { MailboxRemovalSource } from '@app/features/crm/context/crm-sources';
import type { CrmContact } from '@app/features/crm/core/contact';
import type {
  CompanySection,
  ContactSection,
} from '@app/features/crm/core/record';
import {
  createRecordBackAction,
  type RecordBackHandle,
} from '@app/features/crm/crm-record-block';
import { whenListFails } from '@app/features/crm/primitives/list-failure';
import { useCompanyQuery } from '@app/features/crm/queries/companies';
import { useContactQuery } from '@app/features/crm/queries/contacts';
import type { CrmRecordDependencies } from '@app/features/crm/queries/dependencies';
import { crmKeys } from '@app/features/crm/queries/keys';
import {
  createRecordPrivacyCommands,
  createRecordPrivacySource,
  readRecordPrivacy,
} from '@app/features/crm/queries/record-privacy';
import { withReadyGate } from '@app/features/crm/queries/record-ready-gate';
import { keepCrmReadsCurrent } from '@app/features/crm/queries/remote-edits';
import { ShareCrmRecord } from '@app/features/crm/share-record-adapter';
import { Company } from '@app/features/crm/views/company-detail';
import { Contact } from '@app/features/crm/views/contact-detail';
import { CrmRecordAccessFallback } from '@app/features/crm/views/record-access-fallback';
import {
  CompanyRecordActions,
  ContactRecordActions,
} from '@app/features/crm/views/record-actions';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type {
  SplitHandle,
  SplitId,
} from '@components/app/split-layout/layoutManager';
import {
  createParamsState,
  ParamsProvider,
} from '@core/component/ParamsProvider';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type {
  Bucket,
  EntityItem,
  ItemForBucket,
  ItemsForBuckets,
  QuickAccessContextValue,
  QuickAccessList,
  QuickAccessListOptions,
} from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { createBlockOrchestrator } from '@core/orchestrator';
import { fireAndForget } from '@core/util/fireAndForget';
import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import type { EmailEntity } from '@entity';
import { createNotificationSource } from '@notifications';
import { authKeys } from '@queries/auth/keys';
import type { UserInfoData } from '@queries/auth/user-info';
import { staticChannelDirectory } from '@queries/channel/directory';
import { setupQueryPersistence } from '@queries/persistence';
import { revalidateCrmRecordsForSoupUpdates } from '@queries/soup/graphql/crm-record-revalidation';
import type { storageServiceClient } from '@service-storage/client';
import type { CrmRecordVisibilityErrorCode } from '@service-storage/crm-errors';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactDetailResponse } from '@service-storage/generated/schemas/crmContactDetailResponse';
import type { CrmRecordVisibility } from '@service-storage/generated/schemas/crmRecordVisibility';
import type { CrmRecordVisibilityResponse } from '@service-storage/generated/schemas/crmRecordVisibilityResponse';
import { MemoryRouter, Route } from '@solidjs/router';
import {
  QueryClient,
  QueryClientProvider,
  useMutation,
} from '@tanstack/solid-query';
import { DEFAULT_THEMES } from '@theme/constants';
import { applyTheme } from '@theme/utils/themeUtils';
import { err, ok } from 'neverthrow';
import { createSignal, For, type JSX, Show, useContext } from 'solid-js';
import { render } from 'solid-js/web';

type RecordKind = 'company' | 'contact';
type FetchBehavior = 'hold' | 'ok' | BaseFetchErrorCode;
type RecordList =
  | 'emails'
  | 'team'
  | 'files'
  | 'tasks'
  | 'projects'
  | 'calls'
  | 'references';

const SAMPLE_COMPANY: CrmCompanyResponse = {
  id: 'company-1',
  teamId: 'team-1',
  name: 'Example Co',
  hidden: false,
  emailSync: true,
  domains: [
    {
      id: 'domain-1',
      companyId: 'company-1',
      domain: 'example.test',
      createdAt: '2026-12-08T12:00:00Z',
    },
  ],
  createdAt: '2026-12-08T12:00:00Z',
  updatedAt: '2026-12-08T12:00:00Z',
  contacts: [],
};

const SAMPLE_CONTACT: CrmContactDetailResponse = {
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

const thread = (id: string, subject: string, minutesAgo: number) => {
  const at = new Date(Date.UTC(2026, 11, 8, 12, 0) - minutesAgo * 60_000);
  return {
    type: 'email',
    id,
    name: subject,
    ownerId: 'macro|viewer@example.com',
    isRead: true,
    isDraft: false,
    isImportant: false,
    done: false,
    senderName: 'Example Contact',
    senderEmail: SAMPLE_CONTACT.email ?? undefined,
    snippet: subject,
    participants: [
      { email: SAMPLE_CONTACT.email ?? '', name: 'Example Contact' },
    ],
    createdAt: at,
    updatedAt: at,
  } satisfies EmailEntity;
};

const SAMPLE_THREADS = [
  thread('thread-1', 'Kickoff agenda', 5),
  thread('thread-2', 'Pricing follow-up', 10),
  thread('thread-3', 'Contract draft', 15),
];

// `pick=private` makes the company picker's one company private, for a
// person without a company.
const PICK_PRIVATE =
  new URLSearchParams(window.location.search).get('pick') === 'private';
// `leave=1` lets the person leave their company for a second, Team company.
const LEAVE = new URLSearchParams(window.location.search).get('leave') === '1';
const OTHER_COMPANY_ID = 'company-2';

const companyItem: EntityItem = {
  kind: 'entity',
  bucket: 'crm_company',
  id: SAMPLE_COMPANY.id,
  searchText: 'Example Co',
  sortTimestamp: 0,
  timestamps: {},
  data: {
    type: 'crm_company',
    id: SAMPLE_COMPANY.id,
    name: 'Example Co',
    ownerId: SAMPLE_COMPANY.teamId,
    teamId: SAMPLE_COMPANY.teamId,
    hidden: false,
    private: PICK_PRIVATE,
    domains: [],
  },
};

const otherCompanyItem: EntityItem = {
  ...companyItem,
  id: OTHER_COMPANY_ID,
  searchText: 'Other Co',
  data: {
    type: 'crm_company',
    id: OTHER_COMPANY_ID,
    name: 'Other Co',
    ownerId: SAMPLE_COMPANY.teamId,
    teamId: SAMPLE_COMPANY.teamId,
    hidden: false,
    private: false,
    domains: [],
  },
};

/** The company picker's list: the sample company, and with `leave=1` a second. */
function useList(): QuickAccessList;
function useList<B extends Bucket>(
  ...buckets: [B]
): QuickAccessList<ItemForBucket<B>>;
function useList<B extends Bucket[]>(
  ...buckets: B
): QuickAccessList<ItemsForBuckets<B>>;
function useList<const B extends readonly Bucket[]>(
  options: QuickAccessListOptions<B>
): QuickAccessList<ItemForBucket<B[number]>>;
function useList(
  ...args: Bucket[] | [QuickAccessListOptions]
): QuickAccessList {
  const options = args[0];
  const companies =
    typeof options === 'object' && options.buckets.includes('crm_company');
  return {
    items: () => {
      if (!companies) return [];
      return LEAVE ? [companyItem, otherCompanyItem] : [companyItem];
    },
    totalCount: () => {
      if (!companies) return 0;
      return LEAVE ? 2 : 1;
    },
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    loadMore: async () => {},
  };
}

const quickAccess: QuickAccessContextValue = {
  useList,
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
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

/** A tab the CRM context renders, failing as its real list would. */
function FailingTab(props: { failed: boolean; onFailure?: () => void }) {
  whenListFails(
    () => props.failed,
    () => props.onFailure?.()
  );
  return null;
}

function RecordSplit(props: { active: () => boolean; children: JSX.Element }) {
  useHotKeyRoot();
  const [attachSplit, scopeId] = useHotkeyDOMScope('crm-record-split');
  const handle: Partial<SplitHandle> = {
    id: 'crm-record-split' as SplitId,
    content: () => ({ type: 'component', id: 'crm' }),
    currentEntryState: () => undefined,
    registerEntryStateCaptor: () => () => {},
  };
  const panel: Partial<SplitPanelContextType> = {
    handle: handle as SplitHandle,
    splitHotkeyScope: scopeId,
    isPanelActive: props.active,
    panelRef: () => null,
  };
  return (
    <div class="size-full" ref={(element) => attachGlobalDOMScope(element)}>
      <div class="size-full" ref={attachSplit}>
        <SplitPanelContext.Provider value={panel as SplitPanelContextType}>
          {props.children}
        </SplitPanelContext.Provider>
      </div>
    </div>
  );
}

/** The record's real top-bar actions, with the app state its Share dialog reads. */
function RecordActions(props: { record: RecordKind }) {
  return (
    <GlobalAppStateProvider
      notificationSource={createNotificationSource(undefined, () => false)}
      blockOrchestrator={createBlockOrchestrator()}
    >
      <EmailLinksContextProvider>
        <div class="mt-40 flex gap-2 px-4">
          <Show
            when={props.record === 'contact'}
            fallback={<CompanyRecordActions companyId={SAMPLE_COMPANY.id} />}
          >
            <ContactRecordActions contactId={SAMPLE_CONTACT.id} />
          </Show>
        </div>
      </EmailLinksContextProvider>
    </GlobalAppStateProvider>
  );
}

/** A record opened in the desktop workspace by a member without CRM access. */
function DeniedRecord(props: { onBack: () => void }) {
  const panel = useContext(SplitPanelContext);
  return (
    <CrmRecordAccessFallback
      scopeId={panel?.splitHotkeyScope ?? 'global'}
      onBack={props.onBack}
    />
  );
}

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
  const phaseBehaviors: Record<string, FetchBehavior> = {
    error: 'UNAUTHORIZED',
    loaded: 'ok',
  };
  const initialBehavior: FetchBehavior =
    phaseBehaviors[queryParams.get('phase') ?? ''] ?? 'hold';
  const isAdmin = queryParams.get('admin') === '1';
  const accessDenied = queryParams.get('access') === 'denied';
  const realShare = queryParams.get('share') === '1';
  // Share's recipient form shows only to a signed-in viewer.
  if (realShare)
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      authenticated: true,
      id: 'macro|viewer@example.com',
      email: 'viewer@example.com',
    } as UserInfoData);
  // An archive whose list refresh never finishes, so its mutation stays pending.
  const holdArchiveRefresh = queryParams.get('hold') === 'archive';
  // An archive or restore the server has not answered yet.
  const holdVisibilityWrite = queryParams.get('hold') === 'write';
  // A change of who can see the record the server has not answered yet.
  const holdPrivacyWrite = queryParams.get('hold') === 'privacy';
  const heldWrites: { answer: () => void; refuse: () => void }[] = [];
  const answerWrites = () => {
    while (heldWrites.length > 0) heldWrites.shift()?.answer();
  };
  const refuseWrite = () => heldWrites.shift()?.refuse();
  // A contact with a role and a LinkedIn link, whose every change to them is
  // refused.
  const refuseEdits = queryParams.get('edits') === 'refused';
  const editedFields = refuseEdits
    ? { role: 'Owner', linkedinUrl: 'https://www.linkedin.com/in/example' }
    : {};
  const refusedMutation = {
    isPending: false,
    mutate: () => undefined,
    mutateAsync: async (): Promise<CrmContact> => {
      throw new Error('refused');
    },
  };
  // A contact with no company, whose every company choice is refused and
  // counted.
  const refuseCompany = queryParams.get('company') === 'refused';
  const companyFields = (() => {
    if (refuseCompany || PICK_PRIVATE)
      return { companyId: undefined, companyDomain: false };
    if (LEAVE) return { companyDomain: false, personalEmail: true };
    return {};
  })();
  const hiddenRecords = { company: false, contact: false };
  // Private records: `privacy=on` turns them on for the viewer,
  // `visibility=private` starts the record private, `eligibility` refuses Just
  // me, `authoring=0` is a program's read, `put` refuses every change and
  // `read` every read with that code, `companyPrivate=1` puts the person under a
  // private company, and
  // `ownPrivate=1` makes them private on their own too.
  const privateRecords = queryParams.get('privacy') === 'on';
  const privacy: { visibility: CrmRecordVisibility } = {
    visibility:
      queryParams.get('visibility') === 'private' ? 'private' : 'team',
  };
  let eligibility = queryParams.get('eligibility') as
    | CrmRecordVisibilityResponse['eligibility']
    | null;
  // window.answerPrivacyReads({ eligibility } | { fail: true }) changes what
  // later privacy reads answer, as a teammate's change or an outage would.
  let failPrivacyReads = false;
  Object.assign(window, {
    answerPrivacyReads: (next: {
      eligibility?: CrmRecordVisibilityResponse['eligibility'];
      fail?: boolean;
    }) => {
      if (next.eligibility) eligibility = next.eligibility;
      failPrivacyReads = next.fail ?? false;
    },
  });
  const authoring = queryParams.get('authoring') !== '0';
  const putRefusal = queryParams.get(
    'put'
  ) as CrmRecordVisibilityErrorCode | null;
  const readRefusal = queryParams.get(
    'read'
  ) as CrmRecordVisibilityErrorCode | null;
  // Holds the privacy read until the test calls window.finishPrivacyRead();
  // a later read replaces the one waiting.
  const holdPrivacyRead = queryParams.get('privacyRead') === 'held';
  const companyPrivate = queryParams.get('companyPrivate') === '1';
  const ownPrivate = queryParams.get('ownPrivate') === '1';
  const privacyCompanyFields = companyPrivate
    ? {
        company: {
          id: SAMPLE_COMPANY.id,
          name: SAMPLE_COMPANY.name,
          hidden: false,
          private: true,
        },
      }
    : {};
  const [privacyReads, setPrivacyReads] = createSignal(0);
  const [privacyWrites, setPrivacyWrites] = createSignal(0);
  const [feedbackLog, setFeedbackLog] = createSignal<string[]>([]);

  const [record] = createSignal<RecordKind>(initialRecord);
  const [section, setSection] = createSignal<CompanySection | ContactSection>(
    'overview'
  );
  const [hasHistory] = createSignal(initialHistory);
  const [readCount, setReadCount] = createSignal(0);
  const [refetchSettledCount, setRefetchSettledCount] = createSignal(0);
  const [backLog, setBackLog] = createSignal<string[]>([]);
  const [failedList, setFailedList] = createSignal<RecordList>();
  const [recordShown, setRecordShown] = createSignal(true);
  const inSplit = queryParams.get('split') === '1';
  const [recordSplitActive, setRecordSplitActive] = createSignal(
    queryParams.get('split') !== 'background'
  );
  const failingList = (list: RecordList) => ({
    ...emptyList,
    get isError() {
      return failedList() === list;
    },
  });
  // Overview's Recent emails reads the same list as the Emails tab.
  const emails =
    queryParams.get('emails') === 'threads'
      ? Object.assign(failingList('emails'), {
          data: { entities: SAMPLE_THREADS },
        })
      : failingList('emails');
  const [openLog, setOpenLog] = createSignal<string[]>([]);

  let nextBehavior: FetchBehavior = initialBehavior;
  const heldResolvers: Array<(behavior: 'ok' | BaseFetchErrorCode) => void> =
    [];

  const readRecord = async <T,>(value: T) => {
    setReadCount((count) => count + 1);
    const current = nextBehavior;
    const decision =
      current === 'hold'
        ? await new Promise<'ok' | BaseFetchErrorCode>((resolve) => {
            heldResolvers.push(resolve);
          })
        : current;
    return decision === 'ok'
      ? ok(value)
      : err([{ code: decision, message: decision }]);
  };

  const failInitialRead = () => {
    nextBehavior = 'UNAUTHORIZED';
    while (heldResolvers.length > 0) heldResolvers.shift()?.('UNAUTHORIZED');
  };

  const allowRetryRecovery = () => {
    nextBehavior = 'ok';
  };

  const loseAccess = () => {
    nextBehavior = 'UNAUTHORIZED';
  };

  const retireCache = async () => {
    const persistence = setupQueryPersistence({ queryClient, scopes: [] });
    await persistence.retire(() => true);
    persistence.dispose();
    await queryClient.refetchQueries({ type: 'active' });
    setRefetchSettledCount((count) => count + 1);
  };

  const reopenRecord = () => {
    setRecordShown(false);
    setRecordShown(true);
  };

  const failBackgroundRefetch = async (code: BaseFetchErrorCode) => {
    nextBehavior = code;
    const queryKey =
      initialRecord === 'company'
        ? crmKeys.company(SAMPLE_COMPANY.id).queryKey
        : crmKeys.contact(SAMPLE_CONTACT.id).queryKey;
    await queryClient.refetchQueries({ queryKey });
    setRefetchSettledCount((count) => count + 1);
  };

  const storage = new Proxy<Partial<typeof storageServiceClient>>(
    {
      getCompany: () =>
        readRecord({
          ...SAMPLE_COMPANY,
          hidden: hiddenRecords.company,
          private: privacy.visibility === 'private',
        }),
      getContact: () =>
        readRecord({
          ...SAMPLE_CONTACT,
          ...editedFields,
          ...companyFields,
          ...privacyCompanyFields,
          hidden: hiddenRecords.contact,
          private:
            privacy.visibility === 'private' || companyPrivate || ownPrivate,
          ownPrivate: privacy.visibility === 'private' || ownPrivate,
        }),
      getCrmRecordVisibility: async ({ kind, id }) => {
        setPrivacyReads((count) => count + 1);
        if (holdPrivacyRead)
          await new Promise<void>((resolve) => {
            Object.assign(window, { finishPrivacyRead: resolve });
          });
        if (readRefusal)
          return err([{ code: readRefusal, message: readRefusal }]);
        if (failPrivacyReads)
          return err([{ code: 'record_busy', message: 'record_busy' }]);
        if (kind === 'company' && id === OTHER_COMPANY_ID)
          return ok<CrmRecordVisibilityResponse>({
            visibility: 'team',
            authoring,
            eligibility: 'eligible',
          });
        if (kind === 'company' && PICK_PRIVATE)
          return ok<CrmRecordVisibilityResponse>({
            visibility: 'private',
            authoring,
            eligibility: 'eligible',
          });
        const answer: CrmRecordVisibilityResponse = {
          visibility: companyPrivate ? 'private' : privacy.visibility,
          authoring,
        };
        if (authoring)
          answer.eligibility = companyPrivate
            ? 'inherited'
            : (eligibility ?? 'eligible');
        return ok(answer);
      },
      setCrmRecordVisibility: async ({ visibility }) => {
        setPrivacyWrites((count) => count + 1);
        if (holdPrivacyWrite)
          await new Promise<void>((resolve, reject) =>
            heldWrites.push({
              answer: resolve,
              refuse: () => reject(new Error('refused')),
            })
          );
        if (putRefusal) return err([{ code: putRefusal, message: putRefusal }]);
        privacy.visibility = visibility;
        return ok({ visibility, authoring, eligibility: 'eligible' });
      },
    },
    {
      get(target, prop, receiver) {
        if (Reflect.has(target, prop))
          return Reflect.get(target, prop, receiver);
        throw new Error(`Unexpected storage access: ${String(prop)}`);
      },
    }
  ) as typeof storageServiceClient;

  const queryDeps: CrmRecordDependencies = {
    storage,
    client: queryClient,
  };
  keepCrmReadsCurrent(queryClient);

  // A teammate made a record private: the server refuses it from now on when
  // it is this one, and its Soup removal reaches this viewer.
  const teammateHides = async (which: 'this' | 'another') => {
    if (which === 'this') nextBehavior = 'UNAUTHORIZED';
    const shown =
      initialRecord === 'company' ? SAMPLE_COMPANY.id : SAMPLE_CONTACT.id;
    await revalidateCrmRecordsForSoupUpdates([
      {
        __typename: 'GraphqlCacheDeletion',
        graphqlTypeName:
          initialRecord === 'company'
            ? 'GraphqlSoupCrmCompany'
            : 'GraphqlSoupCrmContact',
        entityId:
          which === 'this' ? shown : '00000000-0000-4000-8000-00000000beef',
      },
    ]);
    setRefetchSettledCount((count) => count + 1);
  };

  const setHidden = async (kind: RecordKind, hidden: boolean) => {
    if (holdVisibilityWrite)
      await new Promise<void>((resolve, reject) =>
        heldWrites.push({
          answer: resolve,
          refuse: () => reject(new Error('refused')),
        })
      );
    hiddenRecords[kind] = hidden;
    await queryClient.refetchQueries({
      queryKey:
        kind === 'company'
          ? crmKeys.company(SAMPLE_COMPANY.id).queryKey
          : crmKeys.contact(SAMPLE_CONTACT.id).queryKey,
    });
    if (hidden && holdArchiveRefresh) await new Promise<never>(() => {});
  };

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
  const recordView = () => (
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
          section() === 'team' ? 'overview' : (section() as ContactSection)
        }
        headerToggle={false}
        onBack={back.goBack}
        backLabel={back.label()}
      />
    </Show>
  );

  const baseContext: Partial<CrmContext> = {
    canAccess: () => !accessDenied,
    phoneNumbers: () => ({ enabled: false, loading: false }),
    accessState: () => (accessDenied ? 'denied' : 'allowed'),
    retryAccess: async () => undefined,
    recheckAccess: () => undefined,
    listsEnabled: () => () => false,
    userId: () => undefined,
    isTeamAdmin: () => () => isAdmin,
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
    createCompanySource: (id) => useCompanyQuery(queryDeps, id),
    createContactSource: (id) => withReadyGate(useContactQuery(queryDeps, id)),
    createCompanyContactsSource: () => ({
      contacts: [],
      loadedSearch: '',
      isPending: false,
      isSearching: false,
      get isError() {
        return failedList() === 'team';
      },
      hasNextPage: false,
      isFetchingNextPage: false,
      isFetchNextPageError: false,
      fetchNextPage: async () => undefined,
      refetch: async () => undefined,
    }),
    createCompanyEmails: () => emails,
    createContactEmails: () => emails,
    createRecordFiles: () => failingList('files'),
    createRecordCalls: () => failingList('calls'),
    createRecordReferences: () => failingList('references'),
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
    RecordTasks: (props) => (
      <FailingTab
        failed={failedList() === 'tasks'}
        onFailure={props.onFailure}
      />
    ),
    RecordProjects: (props) => (
      <FailingTab
        failed={failedList() === 'projects'}
        onFailure={props.onFailure}
      />
    ),
    ShareRecord: realShare ? ShareCrmRecord : () => null,
    createContactPhoto: () => () => undefined,
    contactInitials: (name, email) => (name || email || '?').slice(0, 1),
    openBlockedDomains: () => undefined,
    openEmailComposer: () => undefined,
    openTaskComposer: () => undefined,
    openRecordChat: () => undefined,
    feedback: {
      success: () => undefined,
      failure: (message) => setFeedbackLog((prev) => [...prev, message]),
    },
    privateRecordsEnabled: () => () => privateRecords,
    createRecordPrivacy: (record, enabled) =>
      createRecordPrivacySource(queryDeps, record, enabled),
    changeRecordPrivacy: () => createRecordPrivacyCommands(queryDeps),
    readRecordPrivacy: (record) => readRecordPrivacy(queryDeps, record),
    // Deleting a record isn't under test: its button stays hidden.
    recordDeletion: () => ({ enabled: false, loading: false }),
    createMailboxRemoval: () => ({}) as MailboxRemovalSource,
    createNavigation: () => ({
      leaveDeleted: async () => {},
      splitId: undefined,
      openWithSplit: () => undefined,
      canOpenInNewSplit: () => false,
      openPipeline: () => undefined,
      canOpenInNewTab: () => false,
      focusActiveSplit: () => undefined,
      focusShownPipeline: () => false,
      openEntity: (entity, options) =>
        setOpenLog((prev) => [
          ...prev,
          `${entity.id}:${options?.newSplit ? 'new-split' : 'same-split'}`,
        ]),
    }),
    renameCompany: () => noopMutation,
    changeCompanyLogo: () => noopMutation,
    chooseCompanyLogo: () => undefined,
    renameContact: () => noopMutation,
    editContactEmail: () => ({
      isPending: false,
      mutate: () => undefined,
      mutateAsync: async () => SAMPLE_CONTACT as CrmContact,
    }),
    editContactCompany: () =>
      refuseCompany
        ? {
            ...refusedMutation,
            mutateAsync: async (): Promise<CrmContact> => {
              const counted = window as Window & { companySaves?: number };
              counted.companySaves = (counted.companySaves ?? 0) + 1;
              throw new Error('refused');
            },
          }
        : {
            isPending: false,
            mutate: () => undefined,
            mutateAsync: async () => {
              const counted = window as Window & { companySaves?: number };
              counted.companySaves = (counted.companySaves ?? 0) + 1;
              return SAMPLE_CONTACT as CrmContact;
            },
          },
    editContactPhones: () => ({
      isPending: false,
      mutate: () => undefined,
      mutateAsync: async () => SAMPLE_CONTACT as CrmContact,
    }),
    editContactLinkedin: () =>
      refuseEdits
        ? refusedMutation
        : {
            isPending: false,
            mutate: () => undefined,
            mutateAsync: async () => SAMPLE_CONTACT as CrmContact,
          },
    editContactRole: () => refusedMutation,
    editCompanyDomain: () => noopMutation,
    hideCompany: () =>
      useMutation(() => ({
        mutationFn: ({ hidden }: { companyId: string; hidden: boolean }) =>
          setHidden('company', hidden),
      })),
    hideContact: () =>
      useMutation(() => ({
        mutationFn: ({ hidden }: { contactId: string; hidden: boolean }) =>
          setHidden('contact', hidden),
      })),
    copyWebsiteLink: async () => true,
    copyRecordLink: async () => true,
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
              <EmailLinksContextProvider>
                <CrmProvider value={crmContext}>
                  <div
                    class="relative h-screen w-screen bg-panel text-ink"
                    style={{
                      '--mobile-content-inset-top': '56px',
                      '--mobile-content-inset-bottom': '64px',
                    }}
                  >
                    <div class="fixed inset-x-0 top-0 z-50 flex flex-wrap gap-1 p-1 text-xs">
                      <button type="button" onClick={failInitialRead}>
                        Fail read
                      </button>
                      <button type="button" onClick={allowRetryRecovery}>
                        Allow retry recovery
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          fireAndForget(
                            failBackgroundRefetch('SERVER_ERROR'),
                            'crm'
                          )
                        }
                      >
                        Fail transient refetch
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          fireAndForget(
                            failBackgroundRefetch('NOT_FOUND'),
                            'crm'
                          )
                        }
                      >
                        Fail not-found refetch
                      </button>
                      <button type="button" onClick={loseAccess}>
                        Lose access
                      </button>
                      <button
                        type="button"
                        onClick={() => fireAndForget(retireCache(), 'crm')}
                      >
                        Retire cache
                      </button>
                      <button type="button" onClick={answerWrites}>
                        Answer write
                      </button>
                      <button type="button" onClick={refuseWrite}>
                        Refuse write
                      </button>
                      <For
                        each={
                          [
                            'emails',
                            'team',
                            'files',
                            'tasks',
                            'projects',
                            'calls',
                            'references',
                          ] as const
                        }
                      >
                        {(list) => (
                          <button
                            type="button"
                            onClick={() => setFailedList(list)}
                          >
                            Fail {list}
                          </button>
                        )}
                      </For>
                      <button type="button" onClick={reopenRecord}>
                        Reopen record
                      </button>
                      <button
                        type="button"
                        onClick={() => setRecordSplitActive(false)}
                      >
                        Focus another split
                      </button>
                      <button
                        type="button"
                        onClick={() => setRecordSplitActive(true)}
                      >
                        Focus record split
                      </button>
                      <For
                        each={
                          [
                            'team',
                            'emails',
                            'files',
                            'tasks',
                            'projects',
                            'calls',
                          ] as const
                        }
                      >
                        {(tab) => (
                          <button type="button" onClick={() => setSection(tab)}>
                            Switch to {tab}
                          </button>
                        )}
                      </For>
                      <button
                        type="button"
                        onClick={() => setSection('overview')}
                      >
                        Switch to overview
                      </button>
                    </div>
                    {/* Off screen so a phone's bar still leaves the record tappable. */}
                    <div class="sr-only">
                      <button
                        type="button"
                        onClick={() => setRecordShown((shown) => !shown)}
                      >
                        Close or open record
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          fireAndForget(teammateHides('this'), 'crm')
                        }
                      >
                        Teammate hides this record
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          fireAndForget(teammateHides('another'), 'crm')
                        }
                      >
                        Teammate hides another record
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          nextBehavior = 'hold';
                        }}
                      >
                        Hold reads
                      </button>
                    </div>
                    <output data-testid="read-count" class="sr-only">
                      {readCount()}
                    </output>
                    <output data-testid="refetch-settled" class="sr-only">
                      {refetchSettledCount()}
                    </output>
                    <output data-testid="back-log" class="sr-only">
                      {backLog().join('|')}
                    </output>
                    <output data-testid="open-log" class="sr-only">
                      {openLog().join('|')}
                    </output>
                    <output data-testid="privacy-reads" class="sr-only">
                      {privacyReads()}
                    </output>
                    <output data-testid="privacy-writes" class="sr-only">
                      {privacyWrites()}
                    </output>
                    <output data-testid="feedback-log" class="sr-only">
                      {feedbackLog().join('|')}
                    </output>
                    <Show when={accessDenied}>
                      <RecordSplit active={recordSplitActive}>
                        <DeniedRecord
                          onBack={() =>
                            setBackLog((prev) => [...prev, 'close'])
                          }
                        />
                      </RecordSplit>
                    </Show>
                    <Show when={realShare}>
                      <RecordActions record={record()} />
                    </Show>
                    <Show when={recordShown() && !accessDenied}>
                      {inSplit ? (
                        <RecordSplit active={recordSplitActive}>
                          {recordView()}
                        </RecordSplit>
                      ) : (
                        recordView()
                      )}
                    </Show>
                  </div>
                </CrmProvider>
              </EmailLinksContextProvider>
            </ParamsProvider>
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) {
  // `?touch=0` lays the record out for a mouse.
  if (new URLSearchParams(window.location.search).get('touch') !== '0')
    document.documentElement.setAttribute('data-touch-device', 'true');
  const darkTheme =
    DEFAULT_THEMES.find((theme) => theme.mode === 'dark') ?? DEFAULT_THEMES[0];
  applyTheme(darkTheme.id);
  render(
    () => (
      <ChannelDirectoryProvider directory={staticChannelDirectory(() => [])}>
        <QuickAccessContextProvider value={quickAccess}>
          <MemoryRouter>
            <Route path="*" component={CrmRecordUnavailableFixture} />
          </MemoryRouter>
        </QuickAccessContextProvider>
      </ChannelDirectoryProvider>
    ),
    root
  );
}
