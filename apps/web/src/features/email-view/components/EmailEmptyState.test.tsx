import { fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { EmailEmptyState } from './EmailEmptyState';

const view = vi.hoisted(() => ({
  text: '',
  tab: 'all',
  setTab: vi.fn(),
}));

vi.mock('@core/email-link', () => ({
  useEmailLinksStatus: () => () => true,
  useAddInboxFlow: () => async () => {},
}));
vi.mock('../email-view-context', async () => {
  const { parseEmailSearch } = await import('../search/email-search-scope');
  return {
    useEmailView: () => ({
      state: {
        get tab() {
          return view.tab;
        },
        inboxIds: undefined,
      },
      parsedSearch: () => parseEmailSearch(view.text),
      setInboxIds: vi.fn(),
      setTab: view.setTab,
      filtersChanged: () => false,
      clearFilters: vi.fn(),
    }),
  };
});

beforeEach(() => view.setTab.mockClear());
afterEach(() => {
  view.text = '';
  view.tab = 'all';
});

it('says search does not reach Trash, and opens it', () => {
  view.text = 'in:trash invoice';
  render(() => <EmailEmptyState />);

  expect(screen.getByText("Search doesn't reach Trash")).toBeTruthy();
  expect(screen.queryByText(/No results for/)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Open Trash' }));
  expect(view.setTab).toHaveBeenCalledWith('trash');
});

it('says the same of Spam', () => {
  view.text = 'in:spam';
  render(() => <EmailEmptyState />);

  fireEvent.click(screen.getByRole('button', { name: 'Open Spam' }));
  expect(view.setTab).toHaveBeenCalledWith('spam');
});

it('keeps the usual empty search for words alone', () => {
  view.text = 'invoice';
  render(() => <EmailEmptyState />);

  expect(screen.getByText('No results for "invoice"')).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Open Trash' })).toBeNull();
});

it('says nothing of search on the Trash tab, which has none', () => {
  view.text = 'in:trash invoice';
  view.tab = 'trash';
  render(() => <EmailEmptyState />);

  expect(screen.queryByText("Search doesn't reach Trash")).toBeNull();
  expect(screen.queryByRole('button', { name: 'Open Trash' })).toBeNull();
});
