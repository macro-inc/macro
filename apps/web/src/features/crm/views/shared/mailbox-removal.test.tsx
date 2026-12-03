import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import type {
  RestoreDone,
  TrashRemoval,
  TrashRemovalDetail,
} from '../../core/mailbox-removal';
import { TrashRemovalPage, TrashSection } from './mailbox-removal';

const REMOVAL: TrashRemoval = {
  id: 'removal-1',
  linkId: 'link-1',
  mailbox: 'sam@removal.example',
  mailboxUserId: 'macro|sam@removal.example',
  removedBy: 'macro|sam@removal.example',
  removedAt: '2026-12-01T10:00:00Z',
  purgeAfter: '2026-12-31T10:00:00Z',
  companies: 1,
  contacts: 0,
};

const DETAIL: TrashRemovalDetail = {
  removal: REMOVAL,
  companies: [
    {
      id: 'company-1',
      name: 'Beta',
      domain: 'beta.example',
      contacts: 0,
      hidden: false,
    },
  ],
  contacts: [],
};

/** A query that loaded once, then failed to read again. */
function failedRefetch<T>(data: T) {
  return {
    data,
    isPending: false,
    isSuccess: false,
    isLoading: false,
    isError: true,
    refetch: vi.fn(async () => {}),
  };
}

afterEach(cleanup);

it('keeps the Trash on screen when reading it again fails', () => {
  render(() => (
    <TrashSection
      query={failedRefetch([REMOVAL])}
      nameOf={() => 'Sam'}
      restore={{ busy: () => undefined, restore: vi.fn() }}
      onView={vi.fn()}
    />
  ));
  expect(screen.getByRole('alert').textContent).toBe(
    'Couldn’t load the Trash.'
  );
  expect(screen.getByText('From sam@removal.example')).toBeTruthy();
});

it('keeps a removal’s records on screen when reading it again fails', () => {
  render(() => (
    <TrashRemovalPage
      query={failedRefetch(DETAIL)}
      restore={{ busy: () => undefined, restore: vi.fn() }}
      onBack={vi.fn()}
    />
  ));
  expect(screen.getByRole('alert').textContent).toBe(
    'Couldn’t load the Trash.'
  );
  expect(screen.getByText('Beta')).toBeTruthy();
});

it('leaves the page open when a restore started on a closed page finishes', async () => {
  let finish: (done: RestoreDone) => void = () => {};
  const restore = vi.fn(
    () =>
      new Promise<RestoreDone | undefined>((resolve) => {
        finish = resolve;
      })
  );
  const onBack = vi.fn();
  const loaded = { ...failedRefetch(DETAIL), isSuccess: true, isError: false };
  const page = render(() => (
    <TrashRemovalPage
      query={loaded}
      restore={{ busy: () => undefined, restore }}
      onBack={onBack}
    />
  ));
  await userEvent.click(screen.getByRole('button', { name: 'Restore all' }));
  page.unmount();
  finish({
    counted: true,
    restoredCompanies: 1,
    restoredContacts: 0,
    skippedCompanies: 0,
    skippedContacts: 0,
    remaining: 0,
  });
  await Promise.resolve();
  await Promise.resolve();
  expect(restore).toHaveBeenCalledWith({
    removalId: 'removal-1',
    records: undefined,
  });
  expect(onBack).not.toHaveBeenCalled();
});

it('closes the page once a restore empties the removal', async () => {
  const onBack = vi.fn();
  const loaded = { ...failedRefetch(DETAIL), isSuccess: true, isError: false };
  render(() => (
    <TrashRemovalPage
      query={loaded}
      restore={{
        busy: () => undefined,
        restore: vi.fn(async () => ({
          counted: true,
          restoredCompanies: 1,
          restoredContacts: 0,
          skippedCompanies: 0,
          skippedContacts: 0,
          remaining: 0,
        })),
      }}
      onBack={onBack}
    />
  ));
  await userEvent.click(screen.getByRole('button', { name: 'Restore all' }));
  await vi.waitFor(() => expect(onBack).toHaveBeenCalledOnce());
});
