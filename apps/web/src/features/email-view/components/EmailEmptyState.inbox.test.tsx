/** @vitest-environment jsdom */
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { EmailEmptyState } from './EmailEmptyState';

const fixture = vi.hoisted(() => ({
  search: '',
  filtered: false,
  selected: undefined as string[] | undefined,
  links: [] as {
    id: string;
    is_sync_active: boolean;
    needs_reauth: boolean;
    sync_status: string;
    mailbox_issue?: string;
  }[],
}));
vi.mock('@queries/email/focus', () => ({ FOCUS_WINDOW_DAYS: 30 }));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@core/email-link', () => ({
  useEmailLinksStatus: () => () => true,
}));
vi.mock('@queries/email/link', () => ({
  useEmailLinksQuery: () => ({
    isPending: false,
    get data() {
      return { links: fixture.links };
    },
  }),
  useInboxSuggestion: () => ({ isPending: true }),
}));
vi.mock('../email-view-context', () => ({
  useEmailView: () => ({
    state: {
      get inboxIds() {
        return fixture.selected;
      },
      tab: 'important',
      get search() {
        return fixture.search;
      },
    },
    parsedSearch: () => ({ query: fixture.search }),
    filtersChanged: () => fixture.filtered,
  }),
}));
vi.mock('@ui', () => ({
  EmptyStatePanel: (props: {
    title: string;
    description: string;
    children?: JSX.Element;
  }) => (
    <section>
      <h2>{props.title}</h2>
      <p>{props.description}</p>
      {props.children}
    </section>
  ),
  Spinner: () => <span />,
  FilteredHiddenBanner: () => <span />,
}));
afterEach(() => {
  cleanup();
  fixture.search = '';
  fixture.filtered = false;
  fixture.selected = undefined;
  fixture.links = [];
});

it.each([
  { status: 'SYNCING', issue: undefined, search: 'quarterly', filtered: false },
  { status: 'ERROR', issue: 'unknown', search: '', filtered: true },
])(
  'keeps an active search or filter actionable during $status',
  ({ status, issue, search, filtered }) => {
    fixture.search = search;
    fixture.filtered = filtered;
    fixture.links = [
      {
        id: 'selected',
        is_sync_active: true,
        needs_reauth: false,
        sync_status: status,
        mailbox_issue: issue,
      },
    ];
    render(() => <EmailEmptyState onConnect={vi.fn()} />);
    expect(
      screen.getByRole('heading', {
        name: filtered
          ? 'No email matching the filters'
          : 'No results for "quarterly"',
      })
    ).toBeDefined();
  }
);

it('shows first-sync progress instead of Inbox zero and settles without remounting', async () => {
  const [status, setStatus] = createSignal('SYNCING');
  fixture.links = [
    {
      id: 'new-inbox',
      is_sync_active: true,
      needs_reauth: false,
      get sync_status() {
        return status();
      },
    },
  ];
  render(() => <EmailEmptyState onConnect={vi.fn()} />);
  expect(screen.getByRole('status').textContent).toContain(
    'Syncing your inbox'
  );
  expect(screen.queryByText('Inbox zero')).toBeNull();
  setStatus('SYNCED');
  expect(await screen.findByText('Inbox zero')).toBeDefined();
});

it.each([
  { status: 'SYNCING', issue: undefined },
  { status: 'ERROR', issue: 'unknown' },
])(
  'keeps an unselected $status inbox from hiding the selected empty inbox',
  ({ status, issue }) => {
    fixture.selected = ['selected'];
    fixture.links = [
      {
        id: 'other',
        is_sync_active: true,
        needs_reauth: false,
        sync_status: status,
        mailbox_issue: issue,
      },
    ];
    render(() => <EmailEmptyState onConnect={vi.fn()} />);
    expect(screen.getByText('Inbox zero')).toBeDefined();
  }
);

it('does not claim a selected inbox with a sync issue is caught up and recovers without remounting', async () => {
  const [issue, setIssue] = createSignal<string | undefined>('unknown');
  fixture.links = [
    {
      id: 'blocked',
      is_sync_active: true,
      needs_reauth: false,
      sync_status: 'ERROR',
      get mailbox_issue() {
        return issue();
      },
    },
  ];
  render(() => <EmailEmptyState onConnect={vi.fn()} />);
  expect(screen.queryByText('Inbox zero')).toBeNull();
  expect(
    screen.getByRole('heading', {
      name: 'Mailbox sync needs attention',
    })
  ).toBeDefined();
  setIssue(undefined);
  expect(await screen.findByText('Inbox zero')).toBeDefined();
});

it('keeps an unreadable saved password visible as reconnect health, not Inbox zero', () => {
  fixture.links = [
    {
      id: 'selected',
      is_sync_active: true,
      needs_reauth: true,
      sync_status: 'ERROR',
      mailbox_issue: 'credentials_unreadable',
    },
  ];
  render(() => <EmailEmptyState onConnect={vi.fn()} />);
  expect(screen.getByRole('status').textContent).toContain(
    "Macro can't read this mailbox's saved password"
  );
  expect(screen.queryByText('Inbox zero')).toBeNull();
});
