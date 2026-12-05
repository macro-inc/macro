/**
 * @vitest-environment jsdom
 */

import { emailTabSearchUpdate } from '@app/features/email-view/email-route';
import type { SearchOperatorValues } from '@app/features/next-soup/core/search-operator-completions';
import type { SearchOperatorLookup } from '@app/features/next-soup/core/search-operator-filters';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { EmptyState, shouldShowLoadError } from './empty-states';

const LOOKUP: SearchOperatorLookup = {
  userId: 'macro|me@example.com',
  tags: () => [],
  inboxes: () => [],
  channels: (name) => (name.toLowerCase() === 'launchpad' ? ['c1'] : []),
};
const VALUES: SearchOperatorValues = {
  people: [{ id: 'u1', email: 'pine.martin@example.com', name: 'Pine Martin' }],
  tags: [],
  inboxes: [],
  ownInboxes: [],
  channels: [{ id: 'c1', name: 'launchpad' }],
};
const view = vi.hoisted(() => ({
  text: '',
  awaiting: false,
  people: undefined as SearchOperatorValues['people'] | undefined,
  channelsLoading: false,
  // Every channel joined, as the server names them, while the channel list
  // still pages in.
  joined: [] as { id: string; name: string | null }[],

  setSearchText: vi.fn(),
  focusSearchField: vi.fn(),
  openWithSplit: vi.fn(() => ({ status: 'navigating' })),
  // The split showing Mail, when one is open.
  openMail: undefined as { id: string; activate: () => void } | undefined,
}));

vi.mock('@app/features/command/Launcher', () => ({
  useCreateAction: () => vi.fn(),
  useCreatableEnabled: () => () => true,
}));
vi.mock('@channel/CreateChannelModal', () => ({
  openNewChannelModal: vi.fn(),
}));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: vi.fn() }),
}));
vi.mock('@core/email-link', () => ({
  useAddInboxFlow: () => vi.fn(),
  useEmailLinksStatus: () => () => false,
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({ data: undefined }),
  useIsTeamAdmin: () => () => false,
}));
vi.mock('@ui/components/Hotkey', () => ({
  getNormalizedKeyString: () => '⌘K',
}));
vi.mock('./FolderDropZone', () => ({ FolderDropZone: () => null }));
vi.mock('@queries/email/labels', () => ({
  useEmailUserLabelsQuery: () => ({
    isSuccess: true,
    data: {
      labels: [
        { id: 'l1', name: 'Receipts', type: 'User' },
        { id: 'l2', name: 'INBOX', type: 'System' },
        { id: 'l3', name: 'IMPORTANT', type: 'System' },
      ],
    },
  }),
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({
    findOpenView: (content: { id: string }) =>
      content.id === 'mail' && view.openMail
        ? { topLevelSplit: view.openMail }
        : undefined,
  }),
}));
vi.mock('@components/app/split-layout/layout', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useSplitLayout: () => ({ openWithSplit: view.openWithSplit }),
}));
vi.mock('./soup-view-context', () => ({
  useSoupView: () => ({
    activeTab: () => undefined,
    searchText: () => view.text,
    typedSearch: () => true,
    searchAwaitingInput: () => view.awaiting,
    searchBindings: () => [],
    searchOperatorLookup: () =>
      view.channelsLoading
        ? { ...LOOKUP, pending: (kind: string) => kind === 'channel' }
        : LOOKUP,
    setSearchText: view.setSearchText,
    focusSearchField: view.focusSearchField,
  }),
}));
vi.mock('./filters-bar/search-operator-values', () => ({
  createSearchOperatorValues: () => () => ({
    ...VALUES,
    people: view.people ?? VALUES.people,
  }),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|me@example.com',
  useIsAuthenticated: () => () => true,
}));
vi.mock('@queries/channel/joined-names', () => ({
  joinedChannelNamesQueryOptions: (userId: string) => ({
    queryKey: ['joined-channel-names', userId],
    queryFn: async () => view.joined,
  }),
}));
// The contacts directory the people resolver reads: whom each name names, or
// a failed read. A name it doesn't list names nobody.
const directory = vi.hoisted(() => ({
  people: {} as Record<string, string[] | 'fail'>,
  asked: [] as string[],
}));
vi.mock('@service-storage/graphql-contacts', () => ({
  fetchContactNamedPeople: async ({ search }: { search: string }) => {
    directory.asked.push(search);
    const people = directory.people[search];
    if (people === 'fail') throw new Error('directory unavailable');
    return {
      user: {
        contactsNamedBy: (people ?? []).map((userId) => ({ userId })),
      },
    };
  },
}));

beforeEach(() => {
  view.text = '';
  view.awaiting = false;
  view.people = undefined;
  view.channelsLoading = false;
  view.joined = [];
  directory.people = {};
  directory.asked = [];
  view.setSearchText.mockReset();
  view.focusSearchField.mockReset();
  view.openWithSplit.mockClear();
  view.openMail = undefined;
});

function renderSearch() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(() => (
    <QueryClientProvider client={client}>
      <EmptyState listView="search" search />
    </QueryClientProvider>
  ));
}

/** Waits out the resolver's debounce and its reads. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 500));

describe('shouldShowLoadError', () => {
  it('replaces stale rendered rows when the active query has no data', () => {
    expect(
      shouldShowLoadError({
        hasData: false,
        forceEmptyState: false,
      })
    ).toBe(true);
    expect(
      shouldShowLoadError({
        hasData: true,
        forceEmptyState: false,
      })
    ).toBe(false);
    expect(
      shouldShowLoadError({
        hasData: false,
        forceEmptyState: true,
      })
    ).toBe(false);
  });
});

describe('Search empty state', () => {
  it('points to the command menu while the field is empty', () => {
    view.awaiting = true;
    render(() => <EmptyState listView="search" />);
    expect(screen.getByRole('status').textContent).toContain(
      'Press ⌘K to jump to anything or run a command.'
    );
  });
});

describe('Search with nothing found', () => {
  it('says what was typed and why it waits for a word', () => {
    view.text = '-budget';
    view.awaiting = true;
    renderSearch();
    const state = screen.getByRole('status');
    expect(state.textContent).toContain('No results for “-budget”');
    expect(state.textContent).toContain(
      'Words after a minus are left out. Add a word to search for.'
    );
    expect(state.textContent).not.toContain('Press ⌘K');
  });

  it('names the channel that matched nothing and searches the closest', () => {
    view.text = 'budget in:#launch';
    renderSearch();
    expect(screen.getByRole('status').textContent).toContain(
      'No channel named “launch”.'
    );
    fireEvent.click(
      screen.getByRole('button', { name: 'Did you mean #launchpad?' })
    );
    expect(view.setSearchText).toHaveBeenCalledWith('budget in:#launchpad');
    expect(view.focusSearchField).toHaveBeenCalled();
  });

  it('offers the closest channel before the channel list has paged it in', async () => {
    view.text = 'budget in:#boatz';
    view.joined = [{ id: 'c9', name: 'boats' }];
    renderSearch();
    expect(screen.getByRole('status').textContent).toContain(
      'No channel named “boatz”.'
    );
    fireEvent.click(
      await screen.findByRole('button', { name: 'Did you mean #boats?' })
    );
    expect(view.setSearchText).toHaveBeenCalledWith('budget in:#boats');
  });

  it('names a channel or label for in: without #, with the closest', () => {
    view.text = 'budget in:launchpd';
    renderSearch();
    expect(screen.getByRole('status').textContent).toContain(
      'No channel or label named “launchpd”.'
    );
    fireEvent.click(
      screen.getByRole('button', { name: 'Did you mean #launchpad?' })
    );
    expect(view.setSearchText).toHaveBeenCalledWith('budget in:#launchpad');
  });

  it('names nothing an in: without # reaches, a channel or a label', () => {
    for (const text of [
      'budget in:launchpad',
      'budget in:receipts',
      // A label the provider made reaches mail too.
      'budget in:important',
    ]) {
      view.text = text;
      const { unmount } = renderSearch();
      expect(screen.getByRole('status').textContent, text).toContain(
        'Try a different query'
      );
      unmount();
    }
  });

  it('names no channel while channels are still loading', () => {
    view.text = 'budget in:#launch';
    view.channelsLoading = true;
    renderSearch();
    const state = screen.getByRole('status');
    expect(state.textContent).toContain('No results for “budget in:#launch”');
    expect(state.textContent).toContain('Try a different query');
    expect(state.textContent).not.toContain('No channel named');
    expect(screen.queryByRole('button', { name: /Did you mean/ })).toBeNull();
  });

  it('names the person no one goes by, with the closest person', async () => {
    view.text = 'assignee:pine';
    view.awaiting = true;
    renderSearch();
    expect(
      await screen.findByText('No person named “pine”.', { exact: false })
    ).toBeTruthy();
    fireEvent.click(
      screen.getByRole('button', { name: 'Did you mean Pine Martin?' })
    );
    expect(view.setSearchText).toHaveBeenCalledWith(
      'assignee:pine.martin@example.com'
    );
  });

  it('calls an address still being typed not an address', () => {
    view.text = 'assignee:pine@';
    view.awaiting = true;
    renderSearch();
    expect(screen.getByRole('status').textContent).toContain(
      '“pine@” isn’t an address.'
    );
  });
});

it('says no person is named that when nobody matches', async () => {
  view.text = 'budget assignee:pine';
  view.people = [];
  renderSearch();
  expect(
    await screen.findByText('No person named “pine”.', { exact: false })
  ).toBeTruthy();
  expect(screen.queryByRole('button', { name: /Did you mean/ })).toBeNull();
});

describe('a person named in a search that found nothing', () => {
  const state = () => screen.getByRole('status').textContent ?? '';

  it('is not called missing while the name is being asked', async () => {
    view.text = 'budget assignee:pine';
    renderSearch();
    expect(state()).toContain('Try a different query');
    expect(state()).not.toContain('No person named');
    expect(state()).not.toContain('isn’t an address');
    await settle();
    expect(state()).toContain('No person named “pine”.');
  });

  it('is not called missing when the name names someone', async () => {
    view.text = 'budget assignee:pine';
    directory.people = { pine: ['macro|pine.martin@example.com'] };
    renderSearch();
    await settle();
    expect(directory.asked).toEqual(['pine']);
    expect(state()).toContain('Try a different query');
    expect(state()).not.toContain('No person named');
  });

  it('is not called missing when the directory read fails', async () => {
    view.text = 'budget assignee:pine';
    directory.people = { pine: 'fail' };
    renderSearch();
    await settle();
    expect(directory.asked).toEqual(['pine']);
    expect(state()).not.toContain('No person named');
  });

  it('past the five names a search resolves, is not asked or named', async () => {
    view.text =
      'assignee:ana assignee:bo assignee:cy assignee:di assignee:ed assignee:fay';
    view.awaiting = true;
    directory.people = Object.fromEntries(
      ['ana', 'bo', 'cy', 'di', 'ed'].map((name) => [
        name,
        [`macro|${name}@example.com`],
      ])
    );
    renderSearch();
    await settle();
    expect(directory.asked).not.toContain('fay');
    expect(state()).not.toContain('No person named');
  });

  it('after a sender that also searches mail, is left to Mail', async () => {
    view.text = 'invoice from:acme';
    renderSearch();
    await settle();
    expect(directory.asked).toEqual([]);
    expect(state()).not.toContain('No person named');
  });
});

describe('operators that share no kind of item', () => {
  const state = () => screen.getByRole('status').textContent ?? '';

  it.each([
    ['type:task from:me', '“type:task” and “from:me”'],
    [
      'status:open OR status:missed from:me author:me',
      '“status:open OR status:missed from:me” and “author:me”',
    ],
  ])('says %s finds different kinds of items', (text, operators) => {
    view.text = text;
    renderSearch();
    expect(state()).toContain(`${operators} find different kinds of items.`);
  });

  it('asks no name beside them and calls none missing', async () => {
    view.text = 'from:pine assignee:me';
    renderSearch();
    await settle();
    expect(directory.asked).toEqual([]);
    expect(state()).toContain(
      '“from:pine” and “assignee:me” find different kinds of items.'
    );
    expect(state()).not.toContain('No person named');
  });

  it('names no channel beside them and offers no fix', () => {
    view.text = 'in:#launch assignee:me';
    renderSearch();
    expect(state()).toContain(
      '“in:#launch” and “assignee:me” find different kinds of items.'
    );
    expect(screen.queryByRole('button', { name: /Did you mean/ })).toBeNull();
  });
});

describe('Search in a folder its index never holds', () => {
  it('says the search does not reach Trash and opens Mail there', () => {
    view.text = 'in:trash invoice';
    renderSearch();
    expect(screen.getByRole('status').textContent).toContain(
      'Search doesn’t reach Trash'
    );
    expect(screen.getByRole('status').textContent).not.toContain(
      'Try a different query'
    );

    fireEvent.click(screen.getByRole('button', { name: 'Open Trash' }));
    expect(view.openWithSplit).toHaveBeenCalledWith(
      { type: 'component', id: 'mail' },
      expect.objectContaining({
        preferNewSplit: false,
        // A Mail split already open takes the folder.
        allowDuplicate: false,
        search: emailTabSearchUpdate('trash'),
      })
    );
  });

  it('opens the folder in a Mail split already open, leaving Search', () => {
    const activate = vi.fn();
    view.openMail = { id: 'split-mail', activate };
    view.text = 'in:trash';
    renderSearch();
    fireEvent.click(screen.getByRole('button', { name: 'Open Trash' }));
    expect(view.openWithSplit).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'mail' }),
      expect.objectContaining({
        handle: view.openMail,
        allowDuplicate: false,
        search: emailTabSearchUpdate('trash'),
      })
    );
    expect(activate).toHaveBeenCalled();
  });

  it('opens Mail beside Search with Shift', () => {
    view.text = 'in:spam';
    renderSearch();
    expect(screen.getByRole('status').textContent).toContain(
      'Search doesn’t reach Spam'
    );
    fireEvent.click(screen.getByRole('button', { name: 'Open Spam' }), {
      shiftKey: true,
    });
    expect(view.openWithSplit).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'mail' }),
      expect.objectContaining({
        handle: undefined,
        preferNewSplit: true,
        allowDuplicate: false,
        search: emailTabSearchUpdate('spam'),
      })
    );
  });

  it('with Shift, still takes a Mail split already open', () => {
    const activate = vi.fn();
    view.openMail = { id: 'split-mail', activate };
    view.text = 'in:spam';
    renderSearch();
    fireEvent.click(screen.getByRole('button', { name: 'Open Spam' }), {
      shiftKey: true,
    });
    expect(view.openWithSplit).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'mail' }),
      expect.objectContaining({
        handle: view.openMail,
        preferNewSplit: false,
        allowDuplicate: false,
        search: emailTabSearchUpdate('spam'),
      })
    );
    expect(activate).toHaveBeenCalled();
  });

  it('says nothing of Trash for a search that leaves mail out', () => {
    view.text = 'type:task in:trash';
    renderSearch();
    expect(screen.getByRole('status').textContent).not.toContain(
      'Search doesn’t reach'
    );
    expect(screen.queryByRole('button', { name: 'Open Trash' })).toBeNull();
  });

  it('reads the last in: as Mail does, and leaving a folder out changes nothing', () => {
    for (const text of ['in:trash in:inbox invoice', '-in:trash invoice']) {
      view.text = text;
      const { unmount } = renderSearch();
      expect(screen.getByRole('status').textContent, text).toContain(
        'Try a different query'
      );
      expect(screen.queryByRole('button', { name: /^Open / }), text).toBeNull();
      unmount();
    }
  });
});
