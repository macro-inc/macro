vi.mock('@property/tags/drop-deleted-tags', () => ({
  useDropDeletedTags: () => {},
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({}),
}));
vi.mock('@notifications/mark-row-seen', () => ({
  markRowNotificationsSeenOnOpen: vi.fn(),
}));

import type { TagSetResponse } from '@service-properties/generated/schemas/tagSetResponse';
import { cleanup, render } from '@solidjs/testing-library';
import { createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  type EmailViewContext,
  EmailViewProvider,
  useEmailView,
} from './email-view-context';

const mocks = vi.hoisted(() => ({
  navigate: vi.fn(),
  /** The preview guard: claims a selection after the route changes. */
  selectPreview: vi.fn((..._args: unknown[]) => true),
  /** The preview guard's check before navigating. */
  canSelectPreview: vi.fn((..._args: unknown[]) => true),
  useRouteParams: vi.fn(),
  useEmailLinksQuery: vi.fn(),
  /** Whether the remote flag with this PostHog key is on. */
  flag: (_key: string): boolean => true,
  tab: (): string => 'important',
  savedView: (): string | undefined => undefined,
  tagSets: (): TagSetResponse[] => [],
  inboxLabels: (): { id: string; fullName: string; linkId?: string }[] => [],
  /** What the view hands its list: the tab or definition it queries. */
  list: undefined as
    | {
        input: {
          tab: string;
          facets: Record<string, string[]>;
          search: string;
          searchScope: string;
        };
        options: {
          savedView?: () => unknown;
          enabled?: () => boolean;
        };
      }
    | undefined,
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag:
    ({ key }: { key: string }) =>
    () => ({ enabled: mocks.flag(key), loading: false }),
}));
vi.mock('@app/components/list', () => ({
  createListController: () => ({}),
  listOwnedSlotName: (name: string) => name,
}));
vi.mock('@app/components/view-shell', () => ({}));
vi.mock('@app/features/soup', async () => ({
  ...(await import('../soup/filters/facets/selection')),
  ...(await import('../soup/filters/facets/tag-facet')),
}));
vi.mock('@app/features/soup/collection/list-navigation-source', () => ({
  registerListNavigationSource: () => {},
}));
vi.mock('@app/lib/persistence', () => ({
  makePersistedState: <T,>(store: T) => store,
}));
vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/lib/split-router')>()),
  useNavigate: () => mocks.navigate,
  useRouteParams: () => mocks.useRouteParams(),
  useMatches: () => () => [],
  usePane: () => () => 'mail-pane',
  useSplitRouter: () => ({ entry: () => undefined }),
  createSearchParams: () => [
    {
      get tab() {
        return mocks.tab();
      },
      get savedView() {
        return mocks.savedView();
      },
    },
  ],
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));
vi.mock('@components/app/createPreviewSelectionGuard', () => ({
  createPreviewSelectionGuard: () =>
    Object.assign(mocks.selectPreview, {
      canSelect: mocks.canSelectPreview,
    }),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({ handle: { id: 'mail-panel' } }),
  withSplitPanelOwner: (_slot: string, create: () => unknown) => create(),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user' }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@property/tags/tag-sets-context', () => ({
  useTagSets: () => () => mocks.tagSets(),
  useTagSetsReady: () => () => true,
}));
vi.mock('@queries/email/label-names', () => ({
  useEmailInboxLabels: () => () => mocks.inboxLabels(),
}));
vi.mock('@queries/email/link', () => ({
  useEmailLinksQuery: () => mocks.useEmailLinksQuery(),
}));
vi.mock('./persistence', () => ({ createEmailViewPersistence: () => ({}) }));
vi.mock('./queries/use-email-query', () => ({
  useEmailDataSource: (
    input: NonNullable<typeof mocks.list>['input'],
    options: NonNullable<typeof mocks.list>['options']
  ) => {
    mocks.list = { input, options };
    return { items: () => [] };
  },
}));
vi.mock('./route', () => ({
  emailSplitRoute: { id: 'view-mail' },
  emailThreadRoute: { id: 'mail-thread' },
}));
vi.mock('./email-route', () => ({
  emailTabSearch: { namespace: 'mail' },
  emailDetailSearch: { namespace: 'email-detail' },
  emailTabSearchCodec: { serialize: (value: unknown) => value },
}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  mocks.flag = () => true;
  mocks.tab = () => 'important';
  mocks.savedView = () => undefined;
  mocks.tagSets = () => [];
  mocks.list = undefined;
});

function mount() {
  const [linksQuery, setLinksQuery] = createStore({
    isSuccess: false,
    data: { links: [] as { id: string }[] },
  });
  const [params, setParams] = createStore<{ threadId?: string }>({
    threadId: 'open-thread',
  });
  mocks.useEmailLinksQuery.mockReturnValue(linksQuery);
  mocks.useRouteParams.mockReturnValue(params);
  mocks.navigate.mockImplementation(
    (target: { params: { threadId?: string } }) => {
      setParams('threadId', target.params.threadId);
      return { status: 'committed', pane: 0 };
    }
  );
  let view!: EmailViewContext;
  function ReadContext() {
    view = useEmailView();
    return null;
  }
  const { unmount } = render(() => (
    <EmailViewProvider initialState={{ inboxIds: ['saved-inbox'] }}>
      <ReadContext />
    </EmailViewProvider>
  ));
  return { view, setLinksQuery, setParams, unmount };
}

describe('email view inbox reconciliation', () => {
  it('selects an alias atomically without clearing it or navigating twice', () => {
    const { view } = mount();
    view.setAliasFilter({
      inboxId: 'saved-inbox',
      emailAddress: 'Resident@Example.com',
    });
    expect(view.state.aliasFilter).toEqual({
      inboxId: 'saved-inbox',
      emailAddress: 'resident@example.com',
    });
    expect(view.state.inboxIds).toEqual(['saved-inbox']);
    expect(mocks.navigate).toHaveBeenCalledOnce();
    view.setInboxIds(undefined);
    expect(view.state.aliasFilter).toBeUndefined();
    expect(view.state.inboxIds).toBeUndefined();
  });
  it.each([{ links: [] }, { links: [{ id: 'remaining-inbox' }] }])(
    'preserves the thread when loaded accounts invalidate the saved scope: %j',
    ({ links }) => {
      const { view, setLinksQuery } = mount();
      expect(view.state.inboxIds).toEqual(['saved-inbox']);
      expect(view.selectedThread()?.id).toBe('open-thread');

      setLinksQuery({ isSuccess: true, data: { links } });

      expect(view.state.inboxIds).toBeUndefined();
      expect(view.selectedThread()?.id).toBe('open-thread');
      expect(mocks.navigate).not.toHaveBeenCalled();
    }
  );

  it('still closes the thread when the user explicitly selects All inboxes', () => {
    const { view, setLinksQuery } = mount();
    setLinksQuery({
      isSuccess: true,
      data: { links: [{ id: 'saved-inbox' }] },
    });

    view.setInboxIds(undefined);

    expect(view.state.inboxIds).toBeUndefined();
    expect(view.selectedThread()).toBeUndefined();
    expect(mocks.navigate).toHaveBeenCalledOnce();
  });
});

it('narrows a running search to the tab picked, keeping its words', () => {
  const { view } = mount();
  view.setState('search', 'invoice');
  // A search of all mail selects no view.
  expect(view.shownTab()).toBe('search');

  view.setTab('sent');
  expect(view.state.tab).toBe('sent');
  expect(view.state.search).toBe('in:sent invoice');
  expect(view.shownTab()).toBe('sent');

  view.setTab('important');
  expect(view.state.search).toBe('in:signal invoice');
  expect(view.shownTab()).toBe('important');

  view.selectInbox();
  expect(view.state.tab).toBe('important');
  expect(view.state.search).toBe('in:inbox invoice');
  expect(view.shownTab()).toBe('inbox');

  view.setTab('all');
  expect(view.state.search).toBe('invoice');
  expect(view.shownTab()).toBe('search');
});

it('ends a search on a tab the search index has no view of', () => {
  const { view } = mount();
  view.setState('search', 'invoice');
  view.setTab('reminders');
  expect(view.state.search).toBe('');
  expect(view.shownTab()).toBe('reminders');

  view.setState('search', 'invoice');
  view.setTab('scheduled');
  expect(view.state.search).toBe('');
});

it.each([
  ['in:inbox invoice', 'inbox'],
  ['in:focus invoice', 'focus'],
  ['in:signal invoice', 'important'],
  ['in:noise invoice', 'noise'],
  ['in:sent invoice', 'sent'],
  ['invoice', 'search'],
])('shows no Inbox tabs while the field holds %s', (search, shown) => {
  const { view } = mount();
  view.setTab('noise');
  expect(view.showsInboxTabs()).toBe(true);

  view.setState('search', search);
  expect(view.showsInboxTabs()).toBe(false);
  expect(view.shownTab()).toBe(shown);

  view.setState('search', '');
  expect(view.showsInboxTabs()).toBe(true);
  expect(view.shownTab()).toBe('noise');
});

it('keeps the search on screen while an in: filter has no words after it', () => {
  const { view } = mount();
  for (const search of ['in', 'in:', 'in:fo', 'in:focus', 'in:focus ']) {
    view.setState('search', search);
    expect(mocks.list?.input.search).toBe('in');
    expect(mocks.list?.input.searchScope).toBe('all');
    expect(view.shownTab()).toBe('search');
  }

  view.setState('search', 'in:focus d');
  expect(mocks.list?.input.search).toBe('d');
  expect(mocks.list?.input.searchScope).toBe('focus');
  expect(view.shownTab()).toBe('focus');

  // A finished filter goes on with the search it already narrowed.
  view.setState('search', 'in:focus ');
  expect(mocks.list?.input.search).toBe('d');
  expect(mocks.list?.input.searchScope).toBe('focus');

  view.setState('search', '');
  expect(mocks.list?.input.search).toBe('');
});

it.each(['in:', 'in:se', 'in:sent '])(
  'stays on the open tab’s list, under Search, when %s follows no search',
  (search) => {
    const { view } = mount();
    view.setTab('noise');
    view.setState('search', search);
    expect(view.showsInboxTabs()).toBe(false);
    expect(view.shownTab()).toBe('search');
    expect(mocks.list?.input.search).toBe('');
    expect(mocks.list?.input.tab).toBe('noise');
  }
);

it('shows an open, empty field as a search over the open tab’s list', () => {
  const { view } = mount();
  view.setTab('noise');
  const [open, setOpen] = createSignal(false);
  const dispose = createRoot((dispose) => {
    view.registerSearchField({ open, close: () => setOpen(false) });
    return dispose;
  });
  expect(view.shownTab()).toBe('noise');

  setOpen(true);
  expect(view.shownTab()).toBe('search');
  expect(mocks.list?.input.search).toBe('');
  expect(mocks.list?.input.tab).toBe('noise');

  setOpen(false);
  expect(view.shownTab()).toBe('noise');

  // A tab with no search keeps its own name, whatever the field says.
  view.setTab('trash');
  setOpen(true);
  expect(view.shownTab()).toBe('trash');
  dispose();
});

it('opens a tab picked while the field holds no words, ending the search', () => {
  const { view } = mount();
  for (const search of ['in:', 'in:se', 'in:focus ']) {
    view.setTab('important');
    view.setState('search', search);

    view.setTab('sent');
    expect(view.state.tab).toBe('sent');
    expect(view.state.search).toBe('');
    expect(view.shownTab()).toBe('sent');
  }

  view.setTab('noise');
  view.setState('search', 'in:');
  view.selectInbox();
  expect(view.state.search).toBe('');
  expect(view.shownTab()).toBe('noise');
});

it('opens a tab as usual when no search runs', () => {
  const { view } = mount();
  view.setTab('sent');
  expect(view.state.search).toBe('');
  expect(view.shownTab()).toBe('sent');
});

describe('opening a thread', () => {
  it('stops navigating the split once the view has left it', () => {
    const { view, unmount } = mount();
    expect(view.openThread({ id: 'next-thread' })).toBe(true);
    expect(mocks.navigate).toHaveBeenCalledOnce();
    mocks.navigate.mockClear();

    unmount();

    expect(view.openThread({ id: 'later-thread' })).toBe(false);
    expect(mocks.navigate).not.toHaveBeenCalled();
  });

  it('asks the thread it opens to take the keyboard', async () => {
    const { view } = mount();
    view.openThread({ id: 'next-thread' }, { takeKeyboard: true });
    expect(view.threadFocusRequest()).toBe('next-thread');

    await Promise.resolve();
    await Promise.resolve();
    expect(view.threadFocusRequest()).toBe('next-thread');
  });

  it('drops the request when the navigation to the thread is refused', async () => {
    const { view } = mount();
    mocks.navigate.mockReturnValueOnce(
      Promise.resolve({ status: 'cancelled' })
    );

    view.openThread({ id: 'next-thread' }, { takeKeyboard: true });
    expect(view.threadFocusRequest()).toBe('next-thread');

    await vi.waitFor(() => expect(view.threadFocusRequest()).toBeUndefined());
  });

  it('drops the request when another split shows the thread instead', async () => {
    const { view } = mount();
    mocks.navigate.mockReturnValueOnce({ status: 'activated', owner: 1 });

    view.openThread({ id: 'next-thread' }, { takeKeyboard: true });

    await vi.waitFor(() => expect(view.threadFocusRequest()).toBeUndefined());
  });

  it('keeps the request of a later open when an earlier one is refused', async () => {
    const { view } = mount();
    const refusals: ((result: { status: 'cancelled' }) => void)[] = [];
    const refused = () =>
      new Promise<{ status: 'cancelled' }>((resolve) => refusals.push(resolve));
    mocks.navigate
      .mockReturnValueOnce(refused())
      .mockReturnValueOnce(refused());

    view.openThread({ id: 'first-thread' }, { takeKeyboard: true });
    view.openThread({ id: 'later-thread' }, { takeKeyboard: true });
    view.openThread({ id: 'later-thread' }, { takeKeyboard: true });
    for (const refuse of refusals) refuse({ status: 'cancelled' });
    await Promise.resolve();
    await Promise.resolve();

    expect(view.threadFocusRequest()).toBe('later-thread');
  });

  it('asks nothing of a thread another split already shows', () => {
    const { view } = mount();
    mocks.canSelectPreview.mockReturnValueOnce(false);
    expect(view.openThread({ id: 'next-thread' }, { takeKeyboard: true })).toBe(
      true
    );
    expect(mocks.navigate).not.toHaveBeenCalled();
    expect(view.threadFocusRequest()).toBeUndefined();
  });
});

describe('tag view title', () => {
  const qaTag = '019a1f40-2c7e-7d10-9a4b-6f2b0c1d2e40';
  const userTags = (): TagSetResponse[] => [
    {
      scope: 'user',
      options: [
        {
          id: qaTag,
          displayOrder: 0,
          propertyDefinitionId: 'user-tags',
          value: { type: 'string', value: 'QA test tag' },
        },
      ],
    },
  ];

  it('names All after its selected tag filter', () => {
    mocks.tagSets = userTags;
    const { view } = mount();
    view.setTab('all');
    view.setFilters({ facets: { tags: [qaTag] } });
    expect(view.filterViewTitle()).toBe('QA test tag');
  });

  it('keeps the tab name when a tag only filters a tab', () => {
    mocks.tagSets = userTags;
    const { view } = mount();
    view.filterByTag(qaTag);
    expect(view.state.tab).toBe('important');
    expect(view.filterViewTitle()).toBeUndefined();
  });
});

describe('opening a label', () => {
  const larkspur = '019a1f40-2c7e-7d10-9a4b-6f2b0c1d2e41';
  const acme = '019a1f40-2c7e-7d10-9a4b-6f2b0c1d2e42';

  it('shows All mail filtered to the label alone, named after it', () => {
    mocks.inboxLabels = () => [
      { id: larkspur, fullName: 'Customers / Larkspur' },
      { id: acme, fullName: 'Customers / Acme' },
    ];
    const { view } = mount();
    view.setFilters({ facets: { read: ['unread'] } });

    view.openLabel(larkspur);
    expect(view.state.tab).toBe('all');
    expect(view.state.facets.labels).toEqual([larkspur]);
    expect(view.state.facets.read ?? []).toEqual([]);
    expect(view.activeLabelIds()).toEqual([larkspur]);
    expect(view.filterViewTitle()).toBe('Customers / Larkspur');

    view.openLabel(acme);
    expect(view.state.facets.labels).toEqual([acme]);

    // The open label again shows All mail without it.
    view.openLabel(acme);
    expect(view.state.tab).toBe('all');
    expect(view.state.facets.labels ?? []).toEqual([]);
    expect(view.filterViewTitle()).toBeUndefined();
    mocks.inboxLabels = () => [];
  });

  it('counts a label as open only on All', () => {
    const { view } = mount();
    view.openLabel(larkspur);
    view.setTab('sent');
    expect(view.activeLabelIds()).toEqual([]);
  });
});

it('leaves a restored Focus tab when Focus turns off', () => {
  const [flag, setFlag] = createStore({ enabled: true });
  mocks.flag = (key) => key !== 'enable-email-focus' || flag.enabled;
  mocks.tab = () => 'focus';
  const { view } = mount();
  expect(view.state.tab).toBe('focus');
  setFlag('enabled', false);
  expect(view.state.tab).toBe('important');
  view.setTab('focus');
  expect(view.state.tab).toBe('important');
});

describe('saved views', () => {
  const VIEW_ID = '0199a1b2-0000-7000-8000-0000000000f1';
  const OTHER_INBOX = '0199a1b2-0000-7000-8000-0000000000e1';
  const record = {
    id: VIEW_ID,
    ownerId: 'user',
    name: 'Principals',
    sharedTeamId: null,
    revision: 1,
    config: {
      kind: 'email',
      version: 1,
      filters: {
        inboxIds: [OTHER_INBOX],
        participants: [{ type: 'domain', domain: 'example.com' }],
        participantFields: ['from', 'to', 'cc'],
        subject: [],
        starred: false,
        read: 'unread',
        attachments: [],
        calendarInvite: false,
        tags: [],
      },
    },
  };

  /** The URL follows navigation; the detail source knows one view. */
  function mountSavedViews(options: { known: boolean; linkIds?: string[] }) {
    const [search, setSearch] = createStore<{
      tab: string;
      savedView?: string;
    }>({ tab: 'important' });
    mocks.tab = () => search.tab;
    mocks.savedView = () => search.savedView;
    mocks.useEmailLinksQuery.mockReturnValue({
      isSuccess: true,
      data: {
        links: (options.linkIds ?? ['saved-inbox']).map((id) => ({
          id,
          email_address: 'me@example.com',
        })),
      },
    });
    mocks.useRouteParams.mockReturnValue({});
    mocks.navigate.mockImplementation(
      (
        _target: unknown,
        navigation: { search: { mail: { tab: string; savedView?: string } } }
      ) => setSearch({ ...navigation.search.mail })
    );
    let view!: EmailViewContext;
    function ReadContext() {
      view = useEmailView();
      return null;
    }
    render(() => (
      <EmailViewProvider
        initialState={{ inboxIds: ['saved-inbox'] }}
        savedViewSource={(id) => ({
          data: () => {
            if (!id()) return undefined;
            return options.known && id() === VIEW_ID ? record : null;
          },
          viewerId: () => 'user',
          error: () => undefined,
          loading: () => false,
          refresh: async () => {},
        })}
      >
        <ReadContext />
      </EmailViewProvider>
    ));
    return view;
  }

  it('opens a view on All with its filters, tracks edits, and returns to the prior tab', () => {
    const view = mountSavedViews({ known: true });

    view.selectSavedView(VIEW_ID);

    expect(view.savedViewActive()).toBe(true);
    expect(view.state.tab).toBe('all');
    expect(view.state.inboxIds).toEqual([OTHER_INBOX]);
    expect(view.state.facets.read).toEqual(['unread']);
    expect(view.state.conditions?.participants).toEqual([
      { type: 'domain', domain: 'example.com' },
    ]);
    expect(view.savedViews?.view()).toMatchObject({
      kind: 'saved',
      dirty: false,
    });

    view.setFacets({ read: [] });
    expect(view.savedViews?.view()).toMatchObject({ dirty: true });
    view.savedViews?.reset();
    expect(view.state.facets.read).toEqual(['unread']);
    expect(view.savedViews?.view()).toMatchObject({ dirty: false });

    view.setTab('noise');

    expect(view.savedViewActive()).toBe(false);
    expect(view.state.tab).toBe('noise');
    expect(view.state.conditions?.importance).toBe('noise');
    expect(view.state.conditions?.participants).toEqual([]);
    expect(view.state.inboxIds).toEqual(['saved-inbox']);
    expect(view.state.facets).toEqual({ done: ['not-done'] });
  });

  it("opens one of the view's labels with its inbox still picked", () => {
    const label = '019a1f40-2c7e-7d10-9a4b-6f2b0c1d2e43';
    mocks.inboxLabels = () => [
      { id: label, fullName: 'Customers / Larkspur', linkId: OTHER_INBOX },
    ];
    const view = mountSavedViews({
      known: true,
      linkIds: ['saved-inbox', OTHER_INBOX],
    });
    view.selectSavedView(VIEW_ID);

    view.openLabel(label);

    expect(view.savedViewActive()).toBe(false);
    expect(view.state.tab).toBe('all');
    expect(view.state.facets.labels).toEqual([label]);
    expect(view.state.inboxIds).toEqual(['saved-inbox', OTHER_INBOX]);
    mocks.inboxLabels = () => [];
  });

  it('closes an open search field as a view opens and as it is left', () => {
    const view = mountSavedViews({ known: true });
    const [open, setOpen] = createSignal(true);
    const dispose = createRoot((dispose) => {
      view.registerSearchField({ open, close: () => setOpen(false) });
      return dispose;
    });
    expect(view.showsInboxTabs()).toBe(false);

    view.selectSavedView(VIEW_ID);
    expect(open()).toBe(false);

    setOpen(true);
    view.leaveSavedView();
    expect(open()).toBe(false);
    expect(view.state.tab).toBe('important');
    expect(view.showsInboxTabs()).toBe(true);
    dispose();
  });

  it('offers Save view once a tab’s filters change, and Revert withdraws it', () => {
    const view = mountSavedViews({ known: true });
    // The chosen inbox narrows Signal beyond its own filters.
    expect(view.savedViews?.view()).toEqual({ kind: 'default', changed: true });
    view.clearFilters();
    expect(view.savedViews?.view()).toEqual({
      kind: 'default',
      changed: false,
    });

    view.setFilters({ facets: { ...view.state.facets, read: ['unread'] } });
    expect(view.savedViews?.view()).toEqual({ kind: 'default', changed: true });

    view.clearFilters();
    expect(view.savedViews?.view()).toEqual({
      kind: 'default',
      changed: false,
    });
  });

  it('keeps a view scoped to an inbox that is no longer linked', () => {
    const view = mountSavedViews({ known: true });

    view.selectSavedView(VIEW_ID);

    expect(view.state.inboxIds).toEqual([OTHER_INBOX]);
  });

  it('shows a missing view as unavailable instead of listing all mail', () => {
    const view = mountSavedViews({ known: false });

    view.selectSavedView(VIEW_ID);

    expect(view.savedViews?.view().kind).toBe('unavailable');
    expect(mocks.list?.options.enabled?.()).toBe(false);

    view.leaveSavedView();
    expect(view.state.tab).toBe('important');
    expect(view.savedViewActive()).toBe(false);
  });
});

describe('tab filters', () => {
  it('starts a tab from its own filters and queries the tab while they stand', () => {
    const { view } = mount();

    expect(view.state.facets).toEqual({ done: ['not-done'] });
    expect(view.state.conditions?.importance).toBe('signal');
    expect(mocks.list?.input.tab).toBe('important');
    expect(mocks.list?.input.facets).toEqual({});
    expect(mocks.list?.options.savedView?.()).toBeUndefined();

    view.setFacets({ ...view.state.facets, read: ['unread'] });
    expect(mocks.list?.input.tab).toBe('important');
    expect(mocks.list?.input.facets).toEqual({ read: ['unread'] });
  });

  it('lists mail as a view would once a tab’s own filter changes', () => {
    const { view } = mount();

    view.setFilters({ facets: {} });

    expect(view.state.tab).toBe('important');
    expect(mocks.list?.input.tab).toBe('all');
    expect(mocks.list?.options.savedView?.()).toMatchObject({
      conditions: { importance: 'signal' },
    });
  });

  it('clears back to the tab’s own filters and every inbox', () => {
    const { view } = mount();
    const conditions = view.state.conditions;
    if (!conditions) throw new Error('Signal has conditions');
    view.setFilters({
      facets: { read: ['read'] },
      conditions: { ...conditions, subject: ['invoice'] },
    });

    view.clearFilters();

    expect(view.state.facets).toEqual({ done: ['not-done'] });
    expect(view.state.conditions?.subject).toEqual([]);
    expect(view.state.inboxIds).toBeUndefined();
  });

  it('gives each tab its own filters', () => {
    const { view } = mount();
    view.setFacets({ read: ['unread'] });

    view.setTab('favorites');

    expect(view.state.facets).toEqual({});
    expect(view.state.conditions?.starred).toBe(true);
  });
});

describe('a thread another split already shows', () => {
  it('keeps this split active for a step that follows the keyboard', () => {
    const { view } = mount();
    view.openThread({ id: 'next-thread' }, { replace: true, keepActive: true });
    expect(mocks.canSelectPreview).toHaveBeenLastCalledWith(
      { type: 'email', id: 'next-thread' },
      undefined,
      { keepActive: true }
    );
  });

  it('hands the other split the keyboard for a click or Enter', () => {
    const { view } = mount();
    view.openThread({ id: 'next-thread' });
    expect(mocks.canSelectPreview).toHaveBeenLastCalledWith(
      { type: 'email', id: 'next-thread' },
      undefined,
      { focus: true }
    );
  });

  it('keeps this split active when Back reaches it', () => {
    const { setParams } = mount();
    setParams('threadId', 'older-thread');
    expect(mocks.selectPreview).toHaveBeenLastCalledWith(
      { type: 'email', id: 'older-thread' },
      undefined,
      { keepActive: true }
    );
  });
});
