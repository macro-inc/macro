import { t } from '@app/lib/i18n';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import type {
  TrashRemoval,
  TrashRemovalDetail,
} from '../../core/mailbox-removal';
import type { Pipeline } from '../../core/pipeline';
import type { CrmPermissions, CrmTeamRole } from '../../core/team-config';
import type { TrashRestore } from '../../primitives/mailbox-removal';
import {
  deletionRestorePermission,
  restoreNotices,
  TrashRemovalPage,
  TrashSection,
} from './mailbox-removal';

afterEach(cleanup);

const HINT = 'ask-the-delete-role';

function removal(kind: TrashRemoval['kind'], id: string): TrashRemoval {
  const mailbox = kind === 'mailbox';
  return {
    id,
    kind,
    linkId: mailbox ? 'link-1' : null,
    mailbox: mailbox ? 'sam@acme.example' : null,
    mailboxUserId: mailbox ? 'macro|sam@acme.example' : null,
    removedBy: 'macro|me@acme.example',
    removedAt: '2026-12-11T11:15:00Z',
    purgeAfter: '2027-01-10T11:15:00Z',
    companies: 1,
    contacts: 1,
  };
}

const query = <T,>(data: T) => ({
  data,
  isPending: false,
  isSuccess: true,
  isLoading: false,
  isError: false,
  refetch: vi.fn(async () => undefined),
});

function pipelineTrash(pipelines: Pipeline[]) {
  const restore = vi.fn(async (_pipeline: Pipeline) => true);
  return { query: query(pipelines), busy: () => false, restore };
}

function trashRestore() {
  const restore = vi.fn<TrashRestore['restore']>(async () => undefined);
  return { busy: () => undefined, restore };
}

const off = (button: HTMLElement) =>
  (button as HTMLButtonElement).disabled ||
  button.hasAttribute('data-disabled');

function description(button: HTMLElement) {
  const id = button.getAttribute('aria-describedby');
  return id ? document.getElementById(id)?.textContent : undefined;
}

function pressEach() {
  for (const button of screen.getAllByRole('button')) fireEvent.click(button);
}

it('keeps Restore all off on deletions for someone without the delete role, and says why', () => {
  const trash = trashRestore();
  const onView = vi.fn();
  render(() => (
    <TrashSection
      query={query([
        removal('deletion', 'deleted'),
        removal('mailbox', 'removed'),
      ])}
      pipelines={pipelineTrash([])}
      nameOf={() => ''}
      restore={trash}
      deletionHint={() => HINT}
      onView={onView}
    />
  ));

  const unavailable = screen.getAllByRole('button').filter(off);
  expect(unavailable).toHaveLength(1);
  expect(description(unavailable[0])).toBe(HINT);
  pressEach();
  expect(trash.restore.mock.calls).toEqual([[{ removalId: 'removed' }]]);
  expect(onView.mock.calls).toEqual([['deleted'], ['removed']]);
});

it('lets someone with the delete role restore a deletion', () => {
  const trash = trashRestore();
  render(() => (
    <TrashSection
      query={query([removal('deletion', 'deleted')])}
      pipelines={pipelineTrash([])}
      nameOf={() => ''}
      restore={trash}
      deletionHint={() => undefined}
      onView={() => {}}
    />
  ));

  expect(screen.getAllByRole('button').filter(off)).toHaveLength(0);
  pressEach();
  expect(trash.restore.mock.calls).toEqual([[{ removalId: 'deleted' }]]);
});

it('lists a trashed pipeline in a Trash with no removals, and restores it', () => {
  const pipeline: Pipeline = {
    id: 'pipeline-1',
    teamId: 'team-1',
    name: 'Renewals',
    userId: 'macro|me@acme.example',
    recordType: 'company',
    databaseId: 'database-1',
    tableId: 'table-1',
    primaryColumnId: 'column-1',
    sharing: 'private',
    grant: 'owner',
    createdAt: '2026-12-01T09:00:00Z',
    trashedAt: '2026-12-11T11:15:00Z',
  };
  const pipelines = pipelineTrash([pipeline]);
  render(() => (
    <TrashSection
      query={query([])}
      pipelines={pipelines}
      nameOf={() => ''}
      restore={trashRestore()}
      deletionHint={() => undefined}
      onView={() => {}}
    />
  ));

  pressEach();
  expect(pipelines.restore.mock.calls).toEqual([[pipeline]]);
});

it('keeps every Restore on a deletion off for someone without the delete role, and none on a mailbox removal', () => {
  const page = (kind: TrashRemoval['kind']) => {
    const trash = trashRestore();
    const detail: TrashRemovalDetail = {
      removal: removal(kind, kind),
      companies: [
        {
          id: 'company-1',
          name: 'Acme',
          domain: 'acme.example',
          contacts: 1,
          hidden: false,
        },
      ],
      contacts: [
        {
          id: 'contact-1',
          name: 'Sam',
          email: 'sam@acme.example',
          hidden: false,
        },
      ],
    };
    const view = render(() => (
      <TrashRemovalPage
        query={query(detail)}
        nameOf={() => ''}
        restore={trash}
        deletionHint={() => HINT}
        onBack={() => {}}
        onRestored={() => {}}
      />
    ));
    return { trash, view };
  };

  const deletion = page('deletion');
  const restores = screen
    .getAllByRole('button')
    .filter((button) => button.hasAttribute('aria-describedby'));
  expect(restores).toHaveLength(3);
  for (const button of restores) {
    expect(off(button)).toBe(true);
    expect(description(button)).toBe(HINT);
  }
  pressEach();
  expect(deletion.trash.restore).not.toHaveBeenCalled();
  deletion.view.unmount();

  const mailbox = page('mailbox');
  expect(
    screen
      .getAllByRole('button')
      .filter((button) => button.hasAttribute('aria-describedby'))
  ).toHaveLength(0);
  pressEach();
  expect(mailbox.trash.restore).toHaveBeenCalledTimes(3);
});

it('answers a restore the delete role refused with who to ask, not that it is gone', () => {
  const feedback = { success: vi.fn(), failure: vi.fn() };
  const notices = restoreNotices(feedback, () => HINT);

  notices.failed('deletion_permission');
  notices.failed('unavailable');

  expect(feedback.failure.mock.calls).toEqual([[HINT], [t('crm.trashGone')]]);
  expect(feedback.success).not.toHaveBeenCalled();
});

it('sends an admin the delete role left out to an owner, even with settings read before the role changed', () => {
  const ask = (
    role: CrmTeamRole,
    deleteRecords: CrmPermissions['deleteRecords']
  ) =>
    deletionRestorePermission({
      role: () => role,
      permissions: () => ({
        editStages: 'admin',
        moveClosedDeals: 'admin',
        deleteRecords,
      }),
    });

  expect(ask('admin', 'admin')).toBe(ask('admin', 'owner'));
  expect(ask('member', 'owner')).toBe(ask('admin', 'owner'));
  expect(ask('member', 'admin')).not.toBe(ask('member', 'owner'));
});
