import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { buildEntityData } from '../../entity/utils/buildEntityData';

const mocks = vi.hoisted(() => ({
  openBulkEditModal: vi.fn(),
  splitManager: undefined as object | undefined,
  removeHistory: vi.fn(),
  success: vi.fn(),
  restoreFocus: vi.fn(),
  trashEmails: vi.fn(),
}));

// The action pulls in the bulk-edit modal, split manager and toast at module
// scope; only `canExecute` is under test, and it touches none of them.
vi.mock('@app/features/entity/bulk-edit/BulkEditEntityModal', () => ({
  openBulkEditModal: mocks.openBulkEditModal,
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => mocks.splitManager,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  globalRemoveFromSplitHistory: mocks.removeHistory,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.success, failure: vi.fn(), dismiss: vi.fn() },
}));
// The real barrel reaches the query clients, which open websockets under jsdom.
vi.mock('@entity', () => ({
  isEmailEntity: (entity: EntityData) => entity.type === 'email',
}));
vi.mock('../utils', () => ({
  restoreSoupFocus: mocks.restoreFocus,
  trashEmails: mocks.trashEmails,
}));

vi.mock('@app/features/next-soup/filters/configs/', () => ({
  SOUP_FILTERS: [],
}));
vi.mock('@app/features/next-soup/soup-view/sort-options', () => ({
  SORT_CONFIGS: { updated_at: { id: 'updated_at', fn: () => 0 } },
}));
vi.mock('@core/mobile/inputModality', () => ({ isModality: () => false }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('./make-mark-done-action', () => ({
  canExecuteMarkDoneOnView: () => true,
}));

import { createListController } from '@app/components/list/create-list-controller';
import { createSoupState, type SoupRow } from '../create-soup-state';
import {
  type EntityActionListState,
  toEntityActionListState,
} from './entity-action-context';
import { makeDeleteAction } from './make-delete-action';

const ME = 'macro|me@macro.com';

const entity = (
  type: EntityData['type'],
  overrides: Partial<EntityData> = {}
) =>
  ({ type, id: 'e1', name: 'Thing', ownerId: ME, ...overrides }) as EntityData;

const { canExecute, execute } = makeDeleteAction({ userId: () => ME });

beforeEach(() => {
  vi.clearAllMocks();
  mocks.splitManager = undefined;
});

describe('makeDeleteAction.execute', () => {
  it('still confirms for everything else', async () => {
    await execute([entity('document')]);

    expect(mocks.openBulkEditModal).toHaveBeenCalledOnce();
  });

  it('notifies after a confirmed deletion succeeds', async () => {
    const onDeleted = vi.fn();
    const doc = entity('document');
    const action = makeDeleteAction({ userId: () => ME, onDeleted });

    await action.execute([doc]);

    expect(onDeleted).not.toHaveBeenCalled();
    const [{ onFinish }] = mocks.openBulkEditModal.mock.calls[0] as unknown as [
      { onFinish: () => void },
    ];
    onFinish();
    expect(onDeleted).toHaveBeenCalledWith([doc]);
  });

  // The confirmation modal deletes through the DSS mutation, which cannot
  // touch email at all, so an email that reached it was simply never deleted.
  describe('email', () => {
    const email = entity('email', { id: 'thread-1', linkId: 'link-1' });

    beforeEach(() => {
      mocks.trashEmails.mockReturnValue({
        done: Promise.resolve(),
        undo: vi.fn(),
      });
    });

    it('trashes without a confirmation step', async () => {
      const onDeleted = vi.fn();
      const action = makeDeleteAction({ userId: () => ME, onDeleted });

      await action.execute([email]);

      expect(mocks.trashEmails).toHaveBeenCalledWith([
        { id: 'thread-1', linkId: 'link-1' },
      ]);
      expect(mocks.openBulkEditModal).not.toHaveBeenCalled();
      expect(mocks.success).toHaveBeenCalledWith(
        'Moved to Trash',
        expect.anything()
      );
      expect(onDeleted).toHaveBeenCalledWith([email]);
    });

    it('drops trashed threads from split history', async () => {
      mocks.splitManager = {};

      await execute([email]);

      const predicate = mocks.removeHistory.mock.calls[0][1] as (entry: {
        id: string;
      }) => boolean;
      expect(predicate({ id: email.id })).toBe(true);
      expect(predicate({ id: 'other' })).toBe(false);
    });

    it('still confirms the rest of a mixed selection', async () => {
      const doc = entity('document', { id: 'doc-1' });

      await execute([email, doc]);

      expect(mocks.trashEmails).toHaveBeenCalledOnce();
      expect(mocks.openBulkEditModal).toHaveBeenCalledWith(
        expect.objectContaining({ entities: [doc] })
      );
    });
  });
});

type DeleteModal = {
  onPartialDelete: (deleted: EntityData[], remaining: EntityData[]) => void;
  onFinish: () => void;
  onCancel?: () => void;
};
const currentDeleteModal = () =>
  mocks.openBulkEditModal.mock.calls.at(-1)![0] as DeleteModal;

function listState(entities: EntityData[]) {
  let focused: string | undefined = entities[0]?.id;
  const selected = new Set(entities.map((entity) => entity.id));
  const rows = entities.map(
    (original, index) =>
      ({
        id: original.id,
        identityKey: original.id,
        original,
        index,
        group: undefined,
        getIsGrouped: () => false,
        getIsLoadMore: () => false,
        isFocused: () => focused === original.id,
        isSelected: () => selected.has(original.id),
      }) as SoupRow
  );
  const focusSet = vi.fn((id: string | undefined) => {
    focused = id;
  });
  const clear = vi.fn(() => selected.clear());
  const peekOffset = vi.fn<EntityActionListState['navigate']['peekOffset']>(
    (direction, options) => {
      const candidates = direction >= 0 ? rows : rows.toReversed();
      const row = candidates.find((row) => !options?.skip?.(row));
      return row ? { row, index: row.index } : undefined;
    }
  );
  const soup: EntityActionListState = {
    focus: {
      id: () => focused,
      index: () => rows.findIndex((row) => row.id === focused),
      set: focusSet,
    },
    items: {
      count: () => rows.length,
      at: (index) => rows[index],
      get: (id) => rows.find((row) => row.id === id),
    },
    navigate: { peekOffset },
    selection: { clear },
    collapseEntity: { shouldCollapse: () => false, callback: () => undefined },
  };
  return { soup, selected, focusSet, clear, rows };
}

function removedByCleanup(call: number, id: string) {
  const predicate = mocks.removeHistory.mock.calls[call][1] as (entry: {
    id: string;
  }) => boolean;
  return predicate({ id });
}

describe('confirmed partial deletion cleanup', () => {
  const deleted = entity('document', { id: 'deleted' });
  const failed = entity('document', { id: 'failed' });
  const survivor = entity('document', { id: 'survivor' });

  it('notifies direct callers immediately and does not report the same success again after retry', async () => {
    mocks.splitManager = {};
    const onDeleted = vi.fn();
    const action = makeDeleteAction({ userId: () => ME, onDeleted });
    await action.execute([deleted, failed]);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [failed]);
    expect(onDeleted).toHaveBeenCalledWith([deleted]);
    expect(mocks.success).not.toHaveBeenCalled();
    expect(removedByCleanup(0, deleted.id)).toBe(true);
    expect(removedByCleanup(0, failed.id)).toBe(false);
    modal.onFinish();
    expect(onDeleted).toHaveBeenNthCalledWith(2, [failed]);
    expect(onDeleted).toHaveBeenCalledTimes(2);
    expect(removedByCleanup(1, deleted.id)).toBe(false);
    expect(removedByCleanup(1, failed.id)).toBe(true);
  });

  it('cleans successful history/selection before Cancel and restores focus to a failed item', async () => {
    mocks.splitManager = {};
    const { soup, selected, focusSet } = listState([deleted, failed, survivor]);
    const action = makeDeleteAction({ userId: () => ME });
    await action.executeWithSoup([deleted, failed], soup);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [failed]);
    expect(selected.size).toBe(0);
    expect(removedByCleanup(0, deleted.id)).toBe(true);
    expect(removedByCleanup(0, failed.id)).toBe(false);
    expect(mocks.success).not.toHaveBeenCalled();
    modal.onCancel?.();
    expect(focusSet).toHaveBeenLastCalledWith(failed.id);
    expect(mocks.restoreFocus).toHaveBeenLastCalledWith(failed.id);
    expect(mocks.removeHistory).toHaveBeenCalledOnce();
  });

  it('avoids already deleted focus targets after multiple partial attempts and a final success', async () => {
    mocks.splitManager = {};
    const second = entity('document', { id: 'second-deleted' });
    const { soup, focusSet } = listState([deleted, second, failed, survivor]);
    const action = makeDeleteAction({ userId: () => ME });
    await action.executeWithSoup([deleted, second, failed], soup);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [second, failed]);
    modal.onPartialDelete([second], [failed]);
    modal.onFinish();
    expect(mocks.removeHistory).toHaveBeenCalledTimes(3);
    expect(removedByCleanup(2, deleted.id)).toBe(false);
    expect(removedByCleanup(2, second.id)).toBe(false);
    expect(removedByCleanup(2, failed.id)).toBe(true);
    expect(focusSet).toHaveBeenLastCalledWith(survivor.id);
  });

  it('uses a live surviving neighbour if the failed row disappeared before Cancel', async () => {
    const { soup, rows, focusSet } = listState([deleted, failed, survivor]);
    const action = makeDeleteAction({ userId: () => ME });
    await action.executeWithSoup([deleted, failed], soup);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [failed]);
    rows.splice(
      rows.findIndex((row) => row.id === failed.id),
      1
    );
    modal.onCancel?.();
    expect(focusSet).toHaveBeenLastCalledWith(survivor.id);
    expect(mocks.restoreFocus).toHaveBeenLastCalledWith(survivor.id);
  });

  it('does not run the deferred email deletion lane after a partial failure and Cancel', async () => {
    const email = entity('email', { id: 'email' });
    const { soup } = listState([deleted, failed, email]);
    const action = makeDeleteAction({ userId: () => ME });
    await action.executeWithSoup([deleted, failed, email], soup);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [failed]);
    modal.onCancel?.();
    expect(mocks.trashEmails).not.toHaveBeenCalled();
  });
});

function liveListState(
  adapter: 'legacy' | 'controller',
  initial: EntityData[],
  focusId: string
) {
  return createRoot((dispose) => {
    onTestFinished(dispose);
    if (adapter === 'legacy') {
      const soup = createSoupState({ initialData: initial });
      soup.focus.set(focusId);
      return {
        soup,
        setItems: (items: EntityData[]) =>
          soup.setRows(
            items.map((original, index) =>
              soup.buildRow({ id: original.id, original, index })
            )
          ),
      };
    }
    const [items, setItems] = createSignal(initial);
    const controller = createListController({
      items,
      getKey: (item: EntityData) => `row:${item.id}`,
    });
    const soup = toEntityActionListState({
      controller,
      getEntity: (item) => item,
    });
    soup.focus.set(focusId);
    return {
      soup,
      setItems: (next: EntityData[]) => {
        setItems(next);
      },
    };
  });
}

const focusCases = [
  {
    name: 'preserves the originally captured next neighbour',
    initial: ['top', 'before', 'deleted', 'neighbour', 'retry', 'tail'],
    final: ['top', 'before', 'neighbour', 'tail'],
    expected: 'neighbour',
  },
  {
    name: 'skips the rest of a contiguous deleted block',
    initial: ['top', 'before', 'deleted', 'retry', 'neighbour', 'tail'],
    final: ['top', 'before', 'neighbour', 'tail'],
    expected: 'neighbour',
  },
  {
    name: 'falls back to the preceding neighbour at the end of the list',
    initial: ['top', 'before', 'deleted', 'retry'],
    final: ['top', 'before'],
    expected: 'before',
  },
  {
    name: 'keeps the neighbour by identity when rows are inserted or reordered',
    initial: ['top', 'before', 'deleted', 'neighbour', 'retry', 'tail'],
    final: ['inserted', 'top', 'before', 'tail', 'neighbour'],
    expected: 'neighbour',
  },
  {
    name: 'uses the preceding anchor when the next neighbour also disappears',
    initial: ['top', 'before', 'deleted', 'retry', 'neighbour', 'tail'],
    final: ['top', 'before', 'tail'],
    expected: 'before',
  },
  {
    name: 'uses a bounded original position when both anchors disappear',
    initial: ['top', 'before', 'deleted', 'retry', 'neighbour', 'tail'],
    final: ['new-top', 'new-nearby'],
    expected: 'new-nearby',
  },
  {
    name: 'clears focus when no rows remain',
    initial: ['deleted', 'retry'],
    final: [],
    expected: undefined,
  },
];

describe.each(['legacy', 'controller'] as const)(
  'partial delete focus on the real %s list',
  (adapter) => {
    it.each(focusCases)('$name', async ({ initial, final, expected }) => {
      const items = new Map(
        [...initial, ...final].map((id) => [id, entity('document', { id })])
      );
      const { soup, setItems } = liveListState(
        adapter,
        initial.map((id) => items.get(id)!),
        'deleted'
      );
      const deleted = items.get('deleted')!;
      const retry = items.get('retry')!;
      const action = makeDeleteAction({ userId: () => ME });
      await action.executeWithSoup([deleted, retry], soup);
      const modal = currentDeleteModal();
      // Real list updates invalidate the focused row's index. A mock that only
      // skips deleted ids, without losing focus, misses the jump-to-top bug.
      setItems(
        initial.filter((id) => id !== deleted.id).map((id) => items.get(id)!)
      );
      modal.onPartialDelete([deleted], [retry]);
      setItems(final.map((id) => items.get(id)!));
      expect(soup.focus.index()).toBe(-1);
      modal.onFinish();
      const focusId = soup.focus.id();
      expect(
        focusId === undefined ? undefined : soup.items.get(focusId)?.original.id
      ).toBe(expected);
      expect(mocks.restoreFocus).toHaveBeenLastCalledWith(focusId);
    });
  }
);

it('skips grouped headers and load-more rows when anchoring partial-delete focus', async () => {
  const soup = createRoot((dispose) => {
    onTestFinished(dispose);
    return createSoupState();
  });
  const top = entity('document', { id: 'top' });
  const deleted = entity('document', { id: 'deleted' });
  const retry = entity('document', { id: 'retry' });
  const neighbour = entity('document', { id: 'neighbour' });
  const group = {
    key: 'group',
    label: 'Group',
    value: 'group',
    count: 1,
    isExpanded: () => true,
    toggle: () => {},
  };
  const structural = [
    soup.buildRow({
      id: 'header',
      index: 3,
      original: neighbour,
      group,
      isGrouped: true,
    }),
    soup.buildRow({
      id: 'more',
      index: 4,
      original: neighbour,
      group,
      isLoadMore: true,
    }),
  ];
  soup.setRows([
    ...[top, deleted, retry].map((original, index) =>
      soup.buildRow({ id: original.id, original, index })
    ),
    ...structural,
    soup.buildRow({ id: neighbour.id, original: neighbour, index: 5, group }),
  ]);
  soup.focus.set(deleted.id);
  await makeDeleteAction({ userId: () => ME }).executeWithSoup(
    [deleted, retry],
    soup
  );
  const modal = currentDeleteModal();
  modal.onPartialDelete([deleted], [retry]);
  soup.setRows([
    soup.buildRow({ id: top.id, original: top, index: 0 }),
    ...structural.map((row, index) => ({ ...row, index: index + 1 })),
    soup.buildRow({ id: neighbour.id, original: neighbour, index: 3, group }),
  ]);
  expect(soup.focus.index()).toBe(-1);
  modal.onFinish();
  expect(soup.focus.id()).toBe(neighbour.id);
});

it('skips every occurrence of a deleted favorite when choosing the next row', async () => {
  const top = entity('document', { id: 'top' });
  const removed = entity('document', { id: 'removed' });
  const neighbour = entity('document', { id: 'neighbour' });
  const { soup, setRows } = createRoot((dispose) => {
    onTestFinished(dispose);
    const [rows, setRows] = createSignal([
      { key: 'top', entity: top },
      { key: 'favorite', entity: removed },
      { key: 'ordinary', entity: removed },
      { key: 'neighbour', entity: neighbour },
    ]);
    const controller = createListController({
      items: rows,
      getKey: (row) => row.key,
    });
    return {
      soup: toEntityActionListState({
        controller,
        getEntity: (row) => row.entity,
      }),
      setRows,
    };
  });
  soup.focus.set('favorite');
  await makeDeleteAction({ userId: () => ME }).executeWithSoup([removed], soup);
  setRows([
    { key: 'top', entity: top },
    { key: 'neighbour', entity: neighbour },
  ]);
  currentDeleteModal().onFinish();
  expect(soup.focus.id()).toBe('neighbour');
  expect(mocks.restoreFocus).toHaveBeenLastCalledWith('neighbour');
});
describe('makeDeleteAction.canExecute', () => {
  it('only offers session deletion to its owner', () => {
    expect(canExecute(entity('agent_session'))).toBe(true);
    expect(
      canExecute(
        entity('agent_session', { ownerId: 'macro|other@example.com' })
      )
    ).toBe(false);
  });
  it('allows deleting entities the caller owns', () => {
    expect(canExecute(entity('document'))).toBe(true);
    expect(canExecute(entity('chat'))).toBe(true);
  });

  it('refuses entities owned by someone else', () => {
    expect(canExecute(entity('document', { ownerId: 'macro|other' }))).toBe(
      false
    );
  });

  it('allows channel owners, team admins, and participating admins of teammate-owned channels', () => {
    const teammate = 'macro|teammate@example.com';
    const outsider = 'macro|outsider@example.com';
    const action = makeDeleteAction({
      userId: () => ME,
      isTeamAdmin: (teamId) => teamId === 'team-a',
      isAdminOfTeammate: (memberId) => memberId === teammate,
    });
    const blockChannel = buildEntityData({
      id: 'team-channel',
      name: 'Team channel',
      blockName: 'channel',
      channelType: 'team',
      teamId: 'team-a',
      ownerId: outsider,
    });
    expect(blockChannel && action.canExecute(blockChannel)).toBe(true);
    for (const channelType of [
      'private',
      'public',
      'team',
      'direct_message',
    ] as const) {
      expect(action.canExecute(entity('channel', { channelType }))).toBe(true);
      expect(
        action.canExecute(
          entity('channel', {
            channelType,
            teamId: channelType === 'team' ? 'team-a' : undefined,
            ownerId: teammate,
          })
        )
      ).toBe(channelType !== 'direct_message');
      expect(
        action.canExecute(
          entity('channel', {
            channelType,
            teamId: channelType === 'team' ? 'team-a' : undefined,
            ownerId: outsider,
          })
        )
      ).toBe(channelType === 'team');
    }
    expect(
      action.canExecute(
        entity('channel', {
          channelType: 'private',
          ownerId: teammate,
          isParticipant: false,
        })
      )
    ).toBe(false);
    expect(
      action.canExecute(
        entity('channel', {
          channelType: 'public',
          ownerId: teammate,
          isParticipant: false,
        })
      )
    ).toBe(false);
    expect(
      action.canExecute(
        entity('channel', {
          channelType: 'team',
          teamId: 'team-a',
          ownerId: outsider,
          isParticipant: false,
        })
      )
    ).toBe(true);
    expect(
      action.canExecute(
        entity('channel', {
          channelType: 'team',
          teamId: 'team-b',
          ownerId: teammate,
        })
      )
    ).toBe(false);
    expect(
      action.canExecute(
        entity('channel', {
          channelType: 'team',
          ownerId: teammate,
        })
      )
    ).toBe(false);
    expect(
      canExecute(
        entity('channel', {
          channelType: 'team',
          teamId: 'team-a',
          ownerId: teammate,
        })
      )
    ).toBe(false);
  });

  it('refuses channel message and thread rows', () => {
    expect(canExecute(entity('channel_message'))).toBe(false);
    expect(canExecute(entity('channel_thread'))).toBe(false);
  });

  it('offers only what the delete mutation removes', () => {
    expect(canExecute(entity('call'))).toBe(true);
    expect(canExecute(entity('routine'))).toBe(true);
    expect(canExecute(entity('calendar_event'))).toBe(false);
    expect(canExecute(entity('initiative'))).toBe(false);
    expect(canExecute(entity('foreign'))).toBe(false);
  });
  it('only offers database deletion to its owner', () => {
    expect(canExecute(entity('database', { grant: 'owner' }))).toBe(true);
    expect(canExecute(entity('database', { grant: 'edit' }))).toBe(false);
    expect(canExecute(entity('database', { grant: 'view' }))).toBe(false);
  });
});
