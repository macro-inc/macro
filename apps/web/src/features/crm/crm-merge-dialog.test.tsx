import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import type { ParentProps } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { MergeRecordType } from './core/merge';
import { CrmMergeModal } from './crm-merge-dialog';

const state = vi.hoisted(() => ({
  allowed: true,
  recordType: 'company' as MergeRecordType,
  onMerged: vi.fn(),
  success: vi.fn(),
  failure: vi.fn(),
  account: 'account-1' as string | undefined,
  openWithSplit: vi.fn(),
  returnFocus: vi.fn((_keptId: string | undefined) => {}),
}));
vi.mock('./crm-adapter', () => ({ createAppCrmContext: () => ({}) }));
vi.mock('./context/crm-context', () => ({
  CrmProvider: (props: ParentProps) => props.children,
}));
vi.mock('./crm-merge', () => ({
  recordMerge: {
    request: () => ({
      recordType: state.recordType,
      records: [],
      onMerged: state.onMerged,
      returnFocus: state.returnFocus,
    }),
    open: () => true,
    close: vi.fn(),
  },
}));
vi.mock('./views/merge-dialog', () => ({
  MergeDialog: (props: {
    recordType: MergeRecordType;
    onMerged: (merge: {
      survivor: { id: string; name: string; label?: string };
      merged: { id: string; name: string; label?: string }[];
    }) => void;
    onClosedWhileHeld?: () => void;
    onClosedMergeFailed: (message: string) => void;
    returnFocus?: (keptId: string | undefined) => void;
  }) => (
    <>
      <button type="button" onClick={() => props.returnFocus?.('kept')}>
        return focus
      </button>
      <button type="button" onClick={() => props.onClosedWhileHeld?.()}>
        close held
      </button>
      <button
        type="button"
        onClick={() =>
          props.onClosedMergeFailed('The merge into Kept Co didn’t finish.')
        }
      >
        fail closed
      </button>
      <button
        type="button"
        onClick={() =>
          props.onMerged(
            props.recordType === 'company'
              ? {
                  survivor: { id: 'kept', name: 'Kept Co' },
                  merged: [{ id: 'old', name: 'Old Co' }],
                }
              : {
                  survivor: { id: 'pat', name: 'Pat Lee' },
                  merged: [{ id: 'pat-l', name: 'Pat L.' }],
                }
          )
        }
      >
        finish
      </button>
      <button
        type="button"
        onClick={() =>
          props.onMerged({
            survivor: {
              id: 'robin',
              name: 'Robin Okafor',
              label: 'Robin Okafor (robin@harbor.example.com)',
            },
            merged: [
              {
                id: 'r-okafor',
                name: 'Robin Okafor',
                label: 'Robin Okafor (r.okafor@mail.example.com)',
              },
            ],
          })
        }
      >
        finish namesakes
      </button>
    </>
  ),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: state.success, failure: state.failure, dismiss: vi.fn() },
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: state.openWithSplit }),
}));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => state.allowed,
  crmAccessAuthority: { account: () => state.account },
}));

beforeEach(() => {
  state.allowed = true;
  state.recordType = 'company';
  state.onMerged.mockReset();
  state.success.mockReset();
  state.failure.mockReset();
  state.account = 'account-1';
  state.openWithSplit.mockReset();
  state.returnFocus.mockClear();
});
afterEach(cleanup);

it('announces the merge with a way to open the company that stays', () => {
  render(() => <CrmMergeModal />);
  fireEvent.click(screen.getByRole('button', { name: 'finish' }));

  expect(state.onMerged).toHaveBeenCalled();
  expect(state.success).toHaveBeenCalledWith(
    'Companies merged',
    expect.objectContaining({
      subtext: 'Old Co is now part of Kept Co.',
      actions: [expect.objectContaining({ label: 'Open' })],
    })
  );
});

it('announces a merge of people and opens the person who stays', () => {
  state.recordType = 'contact';
  render(() => <CrmMergeModal />);
  fireEvent.click(screen.getByRole('button', { name: 'finish' }));

  expect(state.success).toHaveBeenCalledWith(
    'People merged',
    expect.objectContaining({ subtext: 'Pat L. is merged into Pat Lee.' })
  );
  const [, options] = state.success.mock.calls[0];
  options.actions[0].onClick();
  expect(state.openWithSplit).toHaveBeenCalledWith({
    type: 'contact',
    id: 'pat',
  });
});

it('tells people with one name apart when it announces their merge', () => {
  state.recordType = 'contact';
  render(() => <CrmMergeModal />);
  fireEvent.click(screen.getByRole('button', { name: 'finish namesakes' }));

  expect(state.success).toHaveBeenCalledWith(
    'People merged',
    expect.objectContaining({
      subtext:
        'Robin Okafor (r.okafor@mail.example.com) is merged into Robin Okafor (robin@harbor.example.com).',
    })
  );
});

it('names nothing once CRM access was lost while the merge ran', () => {
  render(() => <CrmMergeModal />);
  state.allowed = false;
  fireEvent.click(screen.getByRole('button', { name: 'finish' }));

  expect(state.onMerged).toHaveBeenCalled();
  expect(state.success).not.toHaveBeenCalled();
});

it('clears the selection when a held merge is closed, not again when it answers later', () => {
  render(() => <CrmMergeModal />);
  fireEvent.click(screen.getByRole('button', { name: 'close held' }));
  expect(state.onMerged).toHaveBeenCalledOnce();

  fireEvent.click(screen.getByRole('button', { name: 'finish' }));
  expect(state.onMerged).toHaveBeenCalledOnce();
  expect(state.success).toHaveBeenCalledWith(
    'Companies merged',
    expect.anything()
  );
});

it('says why a merge closed while it waited didn’t finish', () => {
  render(() => <CrmMergeModal />);
  fireEvent.click(screen.getByRole('button', { name: 'fail closed' }));

  expect(state.failure).toHaveBeenCalledWith(
    'The merge into Kept Co didn’t finish.'
  );
});

it('names nothing to another account signed in on the same page before the merge answered', () => {
  render(() => <CrmMergeModal />);
  state.account = 'account-2';
  fireEvent.click(screen.getByRole('button', { name: 'fail closed' }));
  fireEvent.click(screen.getByRole('button', { name: 'finish' }));

  expect(state.failure).not.toHaveBeenCalled();
  expect(state.success).not.toHaveBeenCalled();
  expect(state.onMerged).toHaveBeenCalledOnce();
});

it('lets the dialog put focus back where the merge was opened from', () => {
  render(() => <CrmMergeModal />);
  fireEvent.click(screen.getByRole('button', { name: 'return focus' }));

  expect(state.returnFocus).toHaveBeenCalledWith('kept');
});
