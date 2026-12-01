import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import {
  createSignal,
  ErrorBoundary,
  type JSX,
  onCleanup,
  type ParentProps,
  Show,
} from 'solid-js';
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import { useCrmContext } from '../context/crm-context';
import type {
  CrmCommentTarget,
  CrmRecordOpenOptions,
} from '../context/workspace-context';
import type { CrmContact } from '../core/contact';
import type {
  CrmRecordRef,
  CrmRecordSection,
  CrmTaskRecord,
} from '../core/record';
import { CrmRecordDetail } from './record-detail';

const taskContext = vi.hoisted(() => ({
  records: [] as (() => CrmTaskRecord)[],
  canAccess: (): boolean => true,
  get record() {
    return this.records.at(-1);
  },
  contactCompanyId: undefined as string | undefined,
  /** The id a contact read answers with, when it is another contact's. */
  contactAnswerId: undefined as string | undefined,
  companyLoaded: false,
  recordError: (): boolean => false,
}));
const createOpenTracker = vi.hoisted(() => vi.fn());
vi.mock('@core/internal/open-tracker', () => ({ createOpenTracker }));
const trackedItems = () =>
  createOpenTracker.mock.calls.map(([block, item]) => [block, item()]);
vi.mock('../context/crm-context', () => ({
  useCrmContext: () => ({
    canAccess: () => taskContext.canAccess(),
    accessState: () => (taskContext.canAccess() ? 'allowed' : 'denied'),
    retryAccess: async () => {},
    createNavigation: () => ({ openWithSplit: vi.fn() }),
    listsEnabled: () => () => false,
    isTeamAdmin: () => () => false,
    openCreateContact: vi.fn(),
    openEmailComposer: vi.fn(),
    openDirectMessage: vi.fn(async () => {}),
    openRecordChat: vi.fn(),
    openTaskComposer: vi.fn(),
    emailAccounts: () => () => [],
    feedback: { success: vi.fn(), failure: vi.fn() },
    PipelineEntries: () => null,
    RecordActivity: (props: {
      record: { type: string; id: string };
      order: number;
    }) => (
      <div
        data-record-activity={`${props.record.type}:${props.record.id}`}
        data-order={props.order}
      />
    ),
    registerTaskComposerRecord: (source: () => CrmTaskRecord) => {
      taskContext.records.push(source);
      return () => {
        const index = taskContext.records.indexOf(source);
        if (index !== -1) taskContext.records.splice(index, 1);
      };
    },
  }),
}));

vi.mock('@ui', async () => ({
  ...(await import('../../../components/ui/utils/classname')),
  Tooltip: (props: ParentProps) => <>{props.children}</>,
  EmptyStatePanel: (props: { title: string }) => <p>{props.title}</p>,
  Button: (props: JSX.ButtonHTMLAttributes<HTMLButtonElement>) => (
    <button {...props} />
  ),
  Dropdown: Object.assign((props: ParentProps) => props.children, {
    Trigger: (props: ParentProps) => (
      <button type="button">{props.children}</button>
    ),
    Content: (props: ParentProps) => props.children,
    Item: (props: ParentProps) => <div>{props.children}</div>,
    Group: (props: ParentProps) => props.children,
    GroupLabel: (props: ParentProps) => props.children,
  }),
}));
vi.mock('@components/app/side-panel', () => ({
  SidePanel: {
    Root: (props: ParentProps) => <>{props.children}</>,
    Layout: (props: ParentProps) => <>{props.children}</>,
    Section: (props: ParentProps<{ title: string; order?: number }>) => (
      <section aria-label={props.title} data-order={props.order}>
        {props.children}
      </section>
    ),
    Toggle: () => null,
  },
}));
vi.mock('@core/component/EntityIcon', () => ({ EntityIcon: () => null }));
vi.mock('@app/components/view-shell/create-frame-width', () => ({
  createFrameWidth: () => () => 1200,
}));
vi.mock('./record-header-actions', () => ({ RecordHeaderActions: () => null }));
vi.mock('./record-details-section', () => ({
  RecordDetailsSection: () => null,
}));
vi.mock('./copy-link-button', () => ({ CrmCopyLinkButton: () => null }));
vi.mock('../components/record-tabs', () => ({
  RecordTabs: (props: { onChange(section: CrmRecordSection): void }) => (
    <button type="button" onClick={() => props.onChange('emails')}>
      Show emails
    </button>
  ),
}));
vi.mock('./use-crm', () => ({
  useCompanyQuery: () => ({
    query: {
      get isError() {
        return taskContext.recordError();
      },
    },
    company: () =>
      taskContext.companyLoaded
        ? { id: 'company-1', name: 'Acme', domains: [] }
        : undefined,
    contacts: () => [],
  }),
  useContactQuery: (contactId: () => string) => ({
    isSuccess: !!taskContext.contactCompanyId,
    get isError() {
      return taskContext.recordError();
    },
    data: taskContext.contactCompanyId
      ? {
          id: taskContext.contactAnswerId ?? contactId(),
          companyId: taskContext.contactCompanyId,
        }
      : undefined,
  }),
  useCrmPermissions: () => ({ canEditCrm: () => true }),
  useIsTeamAdmin: () => () => false,
  useContactEmailsQuery: () => ({
    isEnabled: false,
    isPending: false,
    isError: false,
    isLoading: false,
    data: undefined,
    hasNextPage: false,
    isFetchingNextPage: false,
    isFetchNextPageError: false,
    fetchNextPage: async () => {},
    refetch: async () => {},
  }),
  useCompanyEmailsQuery: () => ({
    isEnabled: false,
    isPending: false,
    isError: false,
    isLoading: false,
    data: undefined,
    hasNextPage: false,
    isFetchingNextPage: false,
    isFetchNextPageError: false,
    fetchNextPage: async () => {},
    refetch: async () => {},
  }),
  useSetCompanyHiddenMutation: () => ({ isPending: false, mutate: vi.fn() }),
  useSetContactHiddenMutation: () => ({ isPending: false, mutate: vi.fn() }),
}));
vi.mock('@solidjs/router', () => ({ useSearchParams: () => [{}] }));
vi.mock('./company-detail', async () => {
  const { useParamNavigationCount, useUrlParams } = await import(
    '@core/component/ParamsProvider'
  );
  return {
    // Reads its linked message the way the Discussion does.
    Company: (props: {
      companyId: string;
      onOpenContact(contact: CrmContact): void;
      onMerged?: (survivorId: string) => void;
    }) => {
      onCleanup(
        useCrmContext().registerTaskComposerRecord(() => ({
          type: 'company',
          id: props.companyId,
        }))
      );
      const params = useUrlParams({ commentId: 'comment_id' });
      const navigations = useParamNavigationCount('comment_id');
      return (
        <>
          <p data-testid="linked-message">
            {`${params.commentId() ?? '-'}:${navigations()}`}
          </p>
          <button
            onClick={() =>
              props.onOpenContact({
                id: 'contact-1',
                companyId: 'company-1',
                name: 'Maya',
                email: 'maya@company.com',
                hidden: false,
                firstInteraction: '',
                lastInteraction: '',
                createdAt: '',
                updatedAt: '',
              })
            }
          >
            Open Maya
          </button>
          <button onClick={() => props.onMerged?.('company-9')}>Merged</button>
        </>
      );
    },
  };
});
vi.mock('./contact-detail', () => ({
  Contact: (props: {
    contactId: string;
    onOpenCompany(companyId: string): boolean;
    onMerged?: (survivorId: string) => void;
  }) => {
    onCleanup(
      useCrmContext().registerTaskComposerRecord(() => ({
        type: 'contact',
        id: props.contactId,
        companyId: taskContext.contactCompanyId,
      }))
    );
    return (
      <div>
        Contact content: {props.contactId}
        <button onClick={() => props.onOpenCompany('company-1')}>
          Open contact company
        </button>
        <button onClick={() => props.onMerged?.('contact-9')}>Merged</button>
      </div>
    );
  },
}));
// The breadcrumb test replaces detail views, while registration tests load their real roots.
vi.mock('./company-contacts-section', () => ({
  CompanyContactsSection: () => null,
}));
vi.mock('../company-discussion-section', () => ({
  CompanyDiscussionSection: () => null,
}));
vi.mock('./company-emails-section', () => ({
  CompanyEmailsSection: () => null,
}));
vi.mock('./company-header', () => ({ CompanyHeader: () => null }));
vi.mock('./recent-emails', () => ({
  CompanyRecentEmails: () => null,
  ContactRecentEmails: () => null,
}));
vi.mock('./record-actions', () => ({
  CompanyRecordActions: () => null,
  ContactRecordActions: () => null,
}));
vi.mock('./company-list-membership', () => ({
  CompanyListsSection: () => null,
}));
vi.mock('./company-properties-section', () => ({
  CompanyPropertiesSection: () => null,
}));
vi.mock('./company-sharing-section', () => ({
  CompanySharingSection: () => null,
}));
vi.mock('./contact-discussion-section', () => ({
  ContactDiscussionSection: () => null,
}));
vi.mock('./contact-emails-section', () => ({
  ContactEmailsSection: () => null,
}));
vi.mock('./contact-header', () => ({ ContactHeader: () => null }));
vi.mock('./record-associations', () => ({
  RecordCallsSection: () => null,
  RecordFilesSection: () => null,
  RecordReferencesSection: () => null,
}));

// Import the real composition once outside the individual behavior-test budget.
// Its cold dependency graph can exceed five seconds on a busy CI worker.
beforeAll(async () => {
  await vi.importActual('./company-detail');
  await vi.importActual('./contact-detail');
}, 30_000);
beforeEach(() => {
  taskContext.canAccess = () => true;
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  taskContext.records.length = 0;
  taskContext.contactCompanyId = undefined;
  taskContext.contactAnswerId = undefined;
  taskContext.companyLoaded = false;
  taskContext.recordError = () => false;
  createOpenTracker.mockReset();
});

/** Stands in for the route: each open hands the detail a new trail. */
function renderDetail(record: CrmRecordRef, viewName: string) {
  const [records, setRecords] = createSignal<readonly CrmRecordRef[]>([record]);
  const [section, setSection] = createSignal<CrmRecordSection>();
  const [commentTarget, setCommentTarget] = createSignal<CrmCommentTarget>();
  const opened = vi.fn();
  const open = (
    trail: readonly CrmRecordRef[],
    options?: CrmRecordOpenOptions
  ) => {
    opened(
      trail.map((entry) => entry.id),
      options
    );
    setRecords(trail.map((entry) => ({ ...entry })));
  };
  const close = vi.fn(() => setRecords([]));
  const merged = vi.fn();
  const failed = vi.fn(() => <div>Navigation failed</div>);
  render(() => (
    <ErrorBoundary fallback={failed}>
      <Show
        when={records().length > 0}
        fallback={
          <button onClick={() => setRecords([record])}>
            Reopen {record.name}
          </button>
        }
      >
        <CrmRecordDetail
          records={records()}
          section={section()}
          commentTarget={commentTarget()}
          viewName={viewName}
          onOpen={open}
          onSectionChange={(next) => {
            setSection(next);
            open(records());
          }}
          onClose={close}
          onMerged={merged}
          navigation={null}
        />
      </Show>
    </ErrorBoundary>
  ));
  return { close, records, failed, setCommentTarget, opened, merged };
}

const crumbs = () =>
  within(screen.getByRole('navigation', { name: 'CRM record location' }))
    .getAllByRole('button')
    .map((button) => button.textContent);

it('removes contact breadcrumbs safely when returning to the company and reopening details', () => {
  const { failed } = renderDetail(
    { type: 'company', id: 'company-1', name: 'Northstar' },
    'Pipeline'
  );
  for (let round = 0; round < 2; round++) {
    fireEvent.click(screen.getByRole('button', { name: 'Open Maya' }));
    expect(crumbs()).toEqual(['Pipeline', 'Northstar', 'Maya']);
    expect(screen.getByText('Contact content: contact-1')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Northstar' }));
    expect(crumbs()).toEqual(['Pipeline', 'Northstar']);
    expect(screen.getByRole('button', { name: 'Open Maya' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Pipeline' }));
    expect(
      screen.queryByRole('navigation', { name: 'CRM record location' })
    ).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Reopen Northstar' }));
  }
  expect(failed).not.toHaveBeenCalled();
});

it('opens a People contact in place and follows its company without duplicating the trail', () => {
  const { close, records } = renderDetail(
    { type: 'contact', id: 'contact-1', name: 'Maya' },
    'People'
  );
  expect(crumbs()).toEqual(['People', 'Maya']);
  expect(screen.getByText('Contact content: contact-1')).toBeTruthy();

  fireEvent.click(screen.getByRole('button', { name: 'Open contact company' }));
  expect(crumbs()).toEqual(['People', 'Maya', 'Company']);
  expect(records().map((record) => record.id)).toEqual([
    'contact-1',
    'company-1',
  ]);

  // The company's contact is already in the trail, so opening it returns there.
  fireEvent.click(screen.getByRole('button', { name: 'Open Maya' }));
  expect(crumbs()).toEqual(['People', 'Maya']);

  fireEvent.click(screen.getByRole('button', { name: 'People' }));
  expect(close).toHaveBeenCalledOnce();
});

it('follows a contact’s company link to a split already showing it, from the trail too', () => {
  const { opened } = renderDetail(
    { type: 'contact', id: 'contact-1', name: 'Maya' },
    'People'
  );
  fireEvent.click(screen.getByRole('button', { name: 'Open contact company' }));
  expect(opened).toHaveBeenLastCalledWith(['contact-1', 'company-1'], {
    followLink: true,
  });
});

it('follows the company link back along the trail to a split already showing it', () => {
  const { opened } = renderDetail(
    { type: 'company', id: 'company-1', name: 'Northstar' },
    'Pipeline'
  );
  fireEvent.click(screen.getByRole('button', { name: 'Open Maya' }));
  // The company is already in the trail; the link still follows it.
  fireEvent.click(screen.getByRole('button', { name: 'Open contact company' }));
  expect(opened).toHaveBeenLastCalledWith(['company-1'], { followLink: true });
  expect(crumbs()).toEqual(['Pipeline', 'Northstar']);
});

it('hands its host the company a shown company was merged into', () => {
  const { merged, opened } = renderDetail(
    { type: 'company', id: 'company-1', name: 'Northstar' },
    'Pipeline'
  );
  fireEvent.click(screen.getByRole('button', { name: 'Merged' }));
  expect(merged).toHaveBeenCalledExactlyOnceWith({
    type: 'company',
    id: 'company-9',
  });
  expect(opened).not.toHaveBeenCalled();
});

it('hands its host the contact a shown contact was merged into', () => {
  const { merged, opened } = renderDetail(
    { type: 'contact', id: 'contact-1', name: 'Maya' },
    'People'
  );
  fireEvent.click(screen.getByRole('button', { name: 'Merged' }));
  expect(merged).toHaveBeenCalledExactlyOnceWith({
    type: 'contact',
    id: 'contact-9',
  });
  expect(opened).not.toHaveBeenCalled();
});

it('hands a company read answering another id to its host, once', async () => {
  const { Company } =
    await vi.importActual<typeof import('./company-detail')>(
      './company-detail'
    );
  taskContext.companyLoaded = true;
  const merged = vi.fn();
  render(() => (
    <>
      <Company companyId="company-0" section="files" onMerged={merged} />
      <Company companyId="COMPANY-1" section="files" onMerged={merged} />
    </>
  ));
  expect(merged).toHaveBeenCalledExactlyOnceWith('company-1');
  // The merged company's page leaves the open to the one it moves to.
  expect(
    createOpenTracker.mock.calls.map(([block, item, options]) => [
      block,
      item(),
      options,
    ])
  ).toEqual([
    ['company', undefined, { ownBlock: true }],
    ['company', 'company-1', { ownBlock: true }],
  ]);
});

it('hands a contact read answering another id to its host, once', async () => {
  const { Contact } =
    await vi.importActual<typeof import('./contact-detail')>(
      './contact-detail'
    );
  taskContext.contactCompanyId = 'company-1';
  taskContext.contactAnswerId = 'contact-1';
  const merged = vi.fn();
  render(() => (
    <>
      <Contact contactId="contact-0" section="files" onMerged={merged} />
      <Contact contactId="CONTACT-1" section="files" onMerged={merged} />
    </>
  ));
  expect(merged).toHaveBeenCalledExactlyOnceWith('contact-1');
  // The merged contact's page leaves the open to the one it moves to.
  expect(
    createOpenTracker.mock.calls.map(([block, item, options]) => [
      block,
      item(),
      options,
    ])
  ).toEqual([
    ['contact', undefined, { ownBlock: true }],
    ['contact', 'contact-1', { ownBlock: true }],
  ]);
});

it('registers the actual company detail while mounted and clears it on unmount', async () => {
  const { Company } =
    await vi.importActual<typeof import('./company-detail')>(
      './company-detail'
    );
  const result = render(() => (
    <Company companyId="company-1" section="files" />
  ));
  expect(taskContext.record?.()).toEqual({ type: 'company', id: 'company-1' });
  expect(trackedItems()).toEqual([['company', undefined]]);
  result.unmount();
  expect(taskContext.record).toBeUndefined();
});

it('lists Properties before References in both information panels', async () => {
  const { Company } =
    await vi.importActual<typeof import('./company-detail')>(
      './company-detail'
    );
  const { Contact } =
    await vi.importActual<typeof import('./contact-detail')>(
      './contact-detail'
    );
  const order = (title: string) =>
    Number(screen.getByRole('region', { name: title }).dataset.order);
  const company = render(() => (
    <Company companyId="company-1" section="files" />
  ));
  expect(order('Properties')).toBeLessThan(order('Email sharing'));
  expect(order('Email sharing')).toBeLessThan(order('References'));
  company.unmount();
  render(() => <Contact contactId="contact-1" section="files" />);
  expect(order('Properties')).toBeLessThan(order('References'));
});

it('shows the company’s Activity in its side panel', async () => {
  const { Company } =
    await vi.importActual<typeof import('./company-detail')>(
      './company-detail'
    );
  render(() => <Company companyId="company-1" section="files" />);
  const section = document.querySelector('[data-record-activity]');
  expect(section?.getAttribute('data-record-activity')).toBe(
    'company:company-1'
  );
});

it('records an open of a company once it has loaded', async () => {
  const { Company } =
    await vi.importActual<typeof import('./company-detail')>(
      './company-detail'
    );
  taskContext.companyLoaded = true;
  render(() => <Company companyId="company-1" section="files" />);
  expect(trackedItems()).toEqual([['company', 'company-1']]);
});

it('registers the actual contact detail with its loaded company', async () => {
  const { Contact } =
    await vi.importActual<typeof import('./contact-detail')>(
      './contact-detail'
    );
  taskContext.contactCompanyId = 'company-1';
  const result = render(() => (
    <Contact contactId="contact-1" section="files" />
  ));
  expect(taskContext.record?.()).toEqual({
    type: 'contact',
    id: 'contact-1',
    companyId: 'company-1',
  });
  expect(trackedItems()).toEqual([['contact', 'contact-1']]);
  result.unmount();
  expect(taskContext.record).toBeUndefined();
});

it('registers an unloaded contact without an unrelated company', async () => {
  const { Contact } =
    await vi.importActual<typeof import('./contact-detail')>(
      './contact-detail'
    );
  const result = render(() => (
    <Contact contactId="contact-2" section="files" />
  ));
  expect(taskContext.record?.()).toEqual({
    type: 'contact',
    id: 'contact-2',
    companyId: undefined,
  });
  expect(trackedItems()).toEqual([['contact', undefined]]);
  result.unmount();
  expect(taskContext.record).toBeUndefined();
});

it.each(['company', 'contact'] as const)(
  'keeps the selected %s association when the detail query fails',
  (type) => {
    const [error, setError] = createSignal(false);
    taskContext.recordError = error;
    taskContext.contactCompanyId = 'company-1';
    renderDetail({ type, id: 'record-1', name: 'Selected record' }, 'Records');
    expect(taskContext.record?.()).toMatchObject({ type, id: 'record-1' });
    setError(true);
    expect(screen.getByText(`This ${type} couldn’t be loaded.`)).toBeTruthy();
    expect(taskContext.record?.()).toMatchObject({ type, id: 'record-1' });
    fireEvent.click(screen.getByRole('button', { name: 'Back to view' }));
    expect(taskContext.record).toBeUndefined();
  }
);
it('keeps the shown record mounted while the route only changes its tab', () => {
  renderDetail({ type: 'contact', id: 'contact-1', name: 'Maya' }, 'People');
  const content = screen.getByText('Contact content: contact-1');
  fireEvent.click(screen.getByRole('button', { name: 'Show emails' }));
  expect(screen.getByText('Contact content: contact-1')).toBe(content);
  expect(crumbs()).toEqual(['People', 'Maya']);
});

it('hands the Discussion each request for a linked message', () => {
  const { setCommentTarget } = renderDetail(
    { type: 'company', id: 'company-1', name: 'Northstar' },
    'Companies'
  );
  const linked = () => screen.getByTestId('linked-message').textContent;
  expect(linked()).toBe('-:0');
  setCommentTarget({ commentId: 'message-1', seek: 'first' });
  expect(linked()).toBe('message-1:1');
  // The same message asked for again scrolls again.
  setCommentTarget({ commentId: 'message-1', seek: 'second' });
  expect(linked()).toBe('message-1:2');
  // Leaving the target, as another tab of the record does, forgets it.
  setCommentTarget(undefined);
  expect(linked()).toBe('-:2');
});
