import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { buildEntityData } from '../../entity/utils/buildEntityData';

const mocks = vi.hoisted(() => ({
  openBulkEditModal: vi.fn(),
  splitManager: undefined as object | undefined,
  removeHistory: vi.fn(),
  releaseHistory: vi.fn(),
  success: vi.fn(),
  restoreFocus: vi.fn(),
  trashEmails: vi.fn(),
  undoTrashWithNotice: vi.fn(
    async (
      _handle: unknown,
      notice: {
        restored?: () => void;
        failed?: () => void;
        onQueuedRestore?: (settled: Promise<boolean>) => void;
      }
    ) => notice.restored?.()
  ),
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
  undoTrashWithNotice: mocks.undoTrashWithNotice,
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
import { createEmailOpenThread } from '../../email-view/primitives/create-email-open-thread';
import { createSoupState, type SoupRow } from '../create-soup-state';
import { removeTrashedEmailsFromHistory } from '../email-trash-history';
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
  mocks.removeHistory.mockReset();
  mocks.removeHistory.mockReturnValue(mocks.releaseHistory);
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

    it('tells its caller when the Trash is undone, before the restore goes out', async () => {
      const onTrashUndone = vi.fn();
      await makeDeleteAction({ userId: () => ME, onTrashUndone }).execute([
        email,
      ]);
      expect(onTrashUndone).not.toHaveBeenCalled();

      (
        mocks.success.mock.calls.at(-1)![1] as {
          actions: { onClick: () => void }[];
        }
      ).actions[0].onClick();
      expect(onTrashUndone).toHaveBeenCalledWith([email], expect.any(Promise));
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

    it('lets Back reach the threads again once Undo restores them, not when it fails', async () => {
      mocks.splitManager = {
        settled: async () => {},
        splits: () => [],
        releaseHistoryRemoval: mocks.releaseHistory,
      };
      const releaseHistory = mocks.releaseHistory;
      const pressUndo = async (outcome: 'restored' | 'failed') => {
        mocks.undoTrashWithNotice.mockImplementationOnce(
          async (_handle, notice) => notice[outcome]?.()
        );
        await execute([email]);
        (
          mocks.success.mock.calls.at(-1)![1] as {
            actions: { onClick: () => void }[];
          }
        ).actions[0].onClick();
        await Promise.resolve();
      };

      await pressUndo('failed');
      expect(releaseHistory).not.toHaveBeenCalled();
      await pressUndo('restored');
      expect(releaseHistory).toHaveBeenCalledOnce();
    });

    it('lets Back reach the threads again when the Trash fails', async () => {
      mocks.splitManager = {
        settled: async () => {},
        splits: () => [],
        releaseHistoryRemoval: mocks.releaseHistory,
      };
      const releaseHistory = mocks.releaseHistory;
      let refuse!: (error: Error) => void;
      mocks.trashEmails.mockReturnValueOnce({
        done: new Promise<void>((_, reject) => {
          refuse = reject;
        }),
        undo: vi.fn(),
      });

      await execute([email]);
      expect(releaseHistory).not.toHaveBeenCalled();
      refuse(new Error('refused'));
      await vi.waitFor(() => expect(releaseHistory).toHaveBeenCalledOnce());
    });

    it('drops trashed threads from split history', async () => {
      mocks.splitManager = {
        settled: async () => {},
        splits: () => [],
        releaseHistoryRemoval: mocks.releaseHistory,
      };

      await execute([email]);
      await Promise.resolve();

      const predicate = mocks.removeHistory.mock.calls[0][1] as (entry: {
        id: string;
      }) => boolean;
      expect(predicate({ id: email.id })).toBe(true);
      expect(predicate({ id: 'other' })).toBe(false);
    });

    it("drops a trashed thread open beside Mail's list from split history", async () => {
      mocks.splitManager = {
        settled: async () => {},
        splits: () => [],
        releaseHistoryRemoval: mocks.releaseHistory,
      };

      await execute([email]);
      await Promise.resolve();

      const predicate = mocks.removeHistory.mock.calls[0][1] as (entry: {
        id: string;
        entryMetadata?: unknown;
      }) => boolean;
      const mail = (threadId?: string) => ({
        id: 'mail',
        entryMetadata: {
          route: {
            matches: [
              { id: 'view-mail', params: {} },
              ...(threadId
                ? [{ id: 'mail-thread', params: { threadId } }]
                : []),
            ],
          },
        },
      });
      expect(predicate(mail(email.id))).toBe(true);
      expect(predicate(mail('other'))).toBe(false);
      expect(predicate(mail())).toBe(false);
    });

    it('waits for navigation and row-follow, then removes older entries for the trashed thread', async () => {
      let finishNavigation!: () => void;
      const navigation = new Promise<void>((resolve) => {
        finishNavigation = resolve;
      });
      const shown = {
        type: 'component',
        id: 'mail',
        entryMetadata: {
          route: {
            matches: [{ id: 'mail-thread', params: { threadId: email.id } }],
          },
        },
      };
      const left = {
        ...shown,
        entryMetadata: {
          route: {
            matches: [
              { id: 'mail-thread', params: { threadId: 'left-thread' } },
            ],
          },
        },
      };
      const standalone = { type: 'email', id: email.id };
      const [shownContent, setShownContent] = createSignal(shown);
      let history = [shown, left, standalone];
      let finishRemoval!: () => void;
      const removed = new Promise<void>((resolve) => {
        finishRemoval = resolve;
      });
      mocks.removeHistory.mockImplementationOnce((_manager, predicate) => {
        history = history.filter((entry) => !predicate(entry));
        finishRemoval();
        return mocks.releaseHistory;
      });
      mocks.splitManager = {
        settled: () => navigation,
        splits: () => [{ content: shownContent() }],
        releaseHistoryRemoval: mocks.releaseHistory,
      };

      removeTrashedEmailsFromHistory([email.id, 'left-thread']);
      await Promise.resolve();
      expect(history).toEqual([shown, left, standalone]);
      finishNavigation();
      await navigation;
      expect(history).toEqual([shown, left, standalone]);
      setShownContent({ ...shown, entryMetadata: { route: { matches: [] } } });
      await removed;
      expect(history).toEqual([]);
    });

    it('stops watching when the last row cannot move the reading pane', async () => {
      vi.useFakeTimers();
      onTestFinished(() => {
        vi.useRealTimers();
      });
      const [shownId, setShownId] = createSignal(email.id);
      let reads = 0;
      const splits = () => {
        reads++;
        return [
          {
            content: {
              type: 'component',
              id: 'mail',
              entryMetadata: {
                route: {
                  matches: [
                    { id: 'mail-thread', params: { threadId: shownId() } },
                  ],
                },
              },
            },
          },
        ];
      };
      const shown = splits()[0].content;
      const other = { ...shown, id: 'other-trashed' };
      let history = [shown, other];
      mocks.removeHistory.mockImplementationOnce((_manager, predicate) => {
        history = history.filter((entry) => !predicate(entry));
        return mocks.releaseHistory;
      });
      mocks.splitManager = {
        settled: async () => {},
        splits,
        releaseHistoryRemoval: mocks.releaseHistory,
      };

      removeTrashedEmailsFromHistory([email.id, other.id]);
      await Promise.resolve();
      await Promise.resolve();
      expect(history).toEqual([shown, other]);
      await vi.runAllTimersAsync();
      expect(history).toEqual([shown]);
      const readsAfterTimeout = reads;
      setShownId('another-thread');
      expect(reads).toBe(readsAfterTimeout);
      expect(vi.getTimerCount()).toBe(0);
    });

    it('keeps restored history when Undo wins the race with navigation', async () => {
      let finishNavigation!: () => void;
      const navigation = new Promise<void>((resolve) => {
        finishNavigation = resolve;
      });
      let history = [{ type: 'email', id: email.id }];
      mocks.removeHistory.mockImplementationOnce((_manager, predicate) => {
        history = history.filter((entry) => !predicate(entry));
        return mocks.releaseHistory;
      });
      mocks.splitManager = {
        settled: () => navigation,
        splits: () => [],
        releaseHistoryRemoval: mocks.releaseHistory,
      };

      const release = removeTrashedEmailsFromHistory([email.id]);
      await Promise.resolve();
      release();
      finishNavigation();
      await navigation;
      expect(history).toEqual([{ type: 'email', id: email.id }]);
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

describe('deleted task history', () => {
  const deleted = entity('document', { id: 'deleted-task' });
  const taskEntry = (routeId: string, taskId: unknown) => ({
    type: 'component',
    id: 'tasks',
    entryMetadata: {
      route: { matches: [{ id: routeId, params: { taskId } }] },
    },
  });

  it('removes all desktop task routes and standalone entries while preserving other history', async () => {
    mocks.splitManager = { settled: async () => {} };
    const kept = [
      taskEntry('tasks-task', 'surviving-task'),
      taskEntry('tasks-project-task', 'surviving-task'),
      taskEntry('tasks-time-task', 'surviving-task'),
      taskEntry('tasks-project', deleted.id),
      taskEntry('tasks-task', 42),
      { type: 'component', id: 'tasks' },
      { type: 'document', id: 'surviving-document' },
      {
        type: 'component',
        id: 'tasks',
        entryMetadata: { route: { matches: null } },
      },
    ];
    let history = [
      ...kept,
      taskEntry('tasks-task', deleted.id),
      taskEntry('tasks-project-task', deleted.id),
      taskEntry('tasks-time-task', deleted.id),
      { type: 'document', id: deleted.id },
    ];
    const removed = Promise.withResolvers<void>();
    mocks.removeHistory.mockImplementationOnce((_manager, predicate) => {
      history = history.filter((entry) => !predicate(entry));
      removed.resolve();
    });
    await execute([deleted]);
    currentDeleteModal().onFinish();
    await removed.promise;
    expect(history).toEqual(kept);
  });

  it('lets the caller leave the task and waits for navigation before removing its history', async () => {
    const navigation = Promise.withResolvers<void>();
    let leaving = false;
    let shown = deleted.id;
    let history = [deleted.id, 'tasks'];
    mocks.splitManager = {
      settled: () => (leaving ? navigation.promise : Promise.resolve()),
    };
    const removed = Promise.withResolvers<void>();
    mocks.removeHistory.mockImplementationOnce((_manager, predicate) => {
      // Pruning aborts in-flight navigation; a premature prune keeps the deleted pane.
      if (shown === 'tasks')
        history = history.filter((id) => !predicate({ id }));
      removed.resolve();
    });
    const action = makeDeleteAction({
      userId: () => ME,
      onDeleted: () => {
        leaving = true;
      },
    });
    await action.execute([deleted]);
    currentDeleteModal().onFinish();
    await Promise.resolve();
    expect(history).toEqual([deleted.id, 'tasks']);
    shown = 'tasks';
    navigation.resolve();
    await removed.promise;
    expect(history).toEqual(['tasks']);
  });

  it('does not prune history after the split manager changes during navigation', async () => {
    const navigation = Promise.withResolvers<void>();
    mocks.splitManager = { settled: () => navigation.promise };
    let history = [deleted.id];
    mocks.removeHistory.mockImplementation((_manager, predicate) => {
      history = history.filter((id) => !predicate({ id }));
    });
    await execute([deleted]);
    currentDeleteModal().onFinish();
    await Promise.resolve();
    mocks.splitManager = { settled: async () => {} };
    navigation.resolve();
    await navigation.promise;
    expect(history).toEqual([deleted.id]);
  });
});

describe('confirmed partial deletion cleanup', () => {
  const deleted = entity('document', { id: 'deleted' });
  const failed = entity('document', { id: 'failed' });
  const survivor = entity('document', { id: 'survivor' });

  it('notifies direct callers immediately and does not report the same success again after retry', async () => {
    mocks.splitManager = { settled: async () => {} };
    const onDeleted = vi.fn();
    const action = makeDeleteAction({ userId: () => ME, onDeleted });
    await action.execute([deleted, failed]);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [failed]);
    expect(onDeleted).toHaveBeenCalledWith([deleted]);
    expect(mocks.success).not.toHaveBeenCalled();
    await Promise.resolve();
    await Promise.resolve();
    expect(removedByCleanup(0, deleted.id)).toBe(true);
    expect(removedByCleanup(0, failed.id)).toBe(false);
    modal.onFinish();
    expect(onDeleted).toHaveBeenNthCalledWith(2, [failed]);
    expect(onDeleted).toHaveBeenCalledTimes(2);
    await Promise.resolve();
    await Promise.resolve();
    expect(removedByCleanup(1, deleted.id)).toBe(false);
    expect(removedByCleanup(1, failed.id)).toBe(true);
  });

  it('cleans successful history/selection before Cancel and restores focus to a failed item', async () => {
    mocks.splitManager = { settled: async () => {} };
    const { soup, selected, focusSet } = listState([deleted, failed, survivor]);
    const action = makeDeleteAction({ userId: () => ME });
    await action.executeWithSoup([deleted, failed], soup);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [failed]);
    expect(selected.size).toBe(0);
    await Promise.resolve();
    await Promise.resolve();
    expect(removedByCleanup(0, deleted.id)).toBe(true);
    expect(removedByCleanup(0, failed.id)).toBe(false);
    expect(mocks.success).not.toHaveBeenCalled();
    modal.onCancel?.();
    expect(focusSet).toHaveBeenLastCalledWith(failed.id);
    expect(mocks.restoreFocus).toHaveBeenLastCalledWith(failed.id);
    expect(mocks.removeHistory).toHaveBeenCalledOnce();
  });

  it('avoids already deleted focus targets after multiple partial attempts and a final success', async () => {
    mocks.splitManager = { settled: async () => {} };
    const second = entity('document', { id: 'second-deleted' });
    const { soup, focusSet } = listState([deleted, second, failed, survivor]);
    const action = makeDeleteAction({ userId: () => ME });
    await action.executeWithSoup([deleted, second, failed], soup);
    const modal = currentDeleteModal();
    modal.onPartialDelete([deleted], [second, failed]);
    modal.onPartialDelete([second], [failed]);
    modal.onFinish();
    await Promise.resolve();
    await Promise.resolve();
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
  focusId: string,
  onFocus?: (target: { entity: EntityData } | undefined) => void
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
      onFocus,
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

describe.each(['legacy', 'controller'] as const)(
  'Undo of an email Trash on the real %s list',
  (adapter) => {
    const ids = ['top', 'trashed', 'next'];
    const emails = new Map(
      [...ids, 'second'].map((id) => [
        id,
        entity('email', { id, linkId: 'link' }),
      ])
    );
    const listed = (...shown: string[]) => shown.map((id) => emails.get(id)!);
    const undoAction = () =>
      (
        mocks.success.mock.calls.at(-1)![1] as {
          actions: { onClick: () => void; keepFocus?: boolean }[];
        }
      ).actions[0];
    const clickUndo = () => undoAction().onClick();

    const listFocused = vi.fn();

    async function trashed(focusScope?: () => string | undefined) {
      const live = liveListState(adapter, listed(...ids), 'trashed', (target) =>
        listFocused(target?.entity.id)
      );
      const focused = () => {
        const id = live.soup.focus.id();
        return id === undefined
          ? undefined
          : live.soup.items.get(id)?.original.id;
      };
      const soup = { ...live.soup, focusScope };
      await makeDeleteAction({ userId: () => ME }).executeWithSoup(
        listed('trashed'),
        soup
      );
      live.setItems(listed('top', 'next'));
      expect(focused()).toBe('next');
      mocks.restoreFocus.mockClear();
      listFocused.mockClear();
      return { ...live, focused, soup };
    }

    beforeEach(() => {
      mocks.trashEmails.mockReturnValue({
        done: new Promise(() => {}),
        undo: vi.fn(),
      });
    });

    it('gives the list the keyboard at once and focuses the restored row once listed', async () => {
      const { setItems, focused, soup } = await trashed();

      clickUndo();
      // Pressing Undo from the keyboard took focus out of the list; the row is
      // not back yet.
      expect(mocks.restoreFocus).toHaveBeenCalledTimes(1);
      expect(focused()).toBe('next');

      setItems(listed(...ids));
      await vi.waitFor(() => expect(focused()).toBe('trashed'));
      expect(mocks.restoreFocus).toHaveBeenLastCalledWith('trashed');
      expect(soup.focus.id()).toBeDefined();
    });

    it.each(['direct', 'queued'] as const)(
      'waits for a %s restore before targeting its optimistic row',
      async (delivery) => {
        const { setItems, focused } = await trashed();
        vi.useFakeTimers();
        onTestFinished(() => {
          vi.useRealTimers();
        });
        const { promise, resolve } = Promise.withResolvers<boolean>();
        mocks.undoTrashWithNotice.mockImplementationOnce(
          async (_handle, notice) => {
            if (delivery === 'queued') notice.onQueuedRestore?.(promise);
            else await promise;
            notice.restored?.();
          }
        );

        clickUndo();
        setItems(listed(...ids));
        // The row can appear optimistically, even after queue admission.
        await vi.advanceTimersByTimeAsync(0);
        expect(focused()).toBe('next');

        setItems(listed('top', 'next'));
        // Time waiting for the write does not use up the list's row timeout.
        await vi.advanceTimersByTimeAsync(6_000);
        resolve(true);
        setItems(listed(...ids));
        await vi.advanceTimersByTimeAsync(0);
        expect(focused()).toBe('trashed');
      }
    );

    it.each([undefined, 'mail:search=agenda'] as const)(
      'leaves focus alone when the list scope changes to %s during replay',
      async (nextScope) => {
        vi.useFakeTimers();
        onTestFinished(() => {
          vi.useRealTimers();
        });
        const [scope, setScope] = createSignal<string | undefined>('mail');
        const { setItems, focused } = await trashed(scope);
        const { promise, resolve } = Promise.withResolvers<boolean>();
        mocks.undoTrashWithNotice.mockImplementationOnce(
          async (_handle, notice) => {
            notice.onQueuedRestore?.(promise);
            notice.restored?.();
          }
        );

        clickUndo();
        await vi.advanceTimersByTimeAsync(0);
        expect(mocks.restoreFocus).toHaveBeenCalledTimes(1);
        setScope(nextScope);
        await vi.advanceTimersByTimeAsync(0);
        if (nextScope === undefined) setScope('mail');
        setItems(listed(...ids));
        resolve(true);
        await vi.advanceTimersByTimeAsync(0);
        expect(focused()).toBe('next');
        expect(mocks.restoreFocus).toHaveBeenCalledTimes(1);
      }
    );

    it('moves the cursor past every trashed row, and back to its row on Undo', async () => {
      const block = ['top', 'trashed', 'second', 'next'];
      const live = liveListState(adapter, listed(...block), 'trashed');
      const focused = () => {
        const id = live.soup.focus.id();
        return id === undefined
          ? undefined
          : live.soup.items.get(id)?.original.id;
      };
      await makeDeleteAction({ userId: () => ME }).executeWithSoup(
        listed('trashed', 'second'),
        live.soup
      );
      expect(focused()).toBe('next');
      live.setItems(listed('top', 'next'));
      expect(focused()).toBe('next');

      clickUndo();
      live.setItems(listed(...block));
      await vi.waitFor(() => expect(focused()).toBe('trashed'));
    });

    it('moves the cursor past every trashed row when the Trash hides them at once', async () => {
      const live = liveListState(
        adapter,
        listed('top', 'trashed', 'second', 'next'),
        'trashed'
      );
      // Mail hides the rows a Trash takes out before it returns.
      mocks.trashEmails.mockImplementationOnce(() => {
        live.setItems(listed('top', 'next'));
        return { done: new Promise(() => {}), undo: vi.fn() };
      });
      await makeDeleteAction({ userId: () => ME }).executeWithSoup(
        listed('trashed', 'second'),
        live.soup
      );
      const id = live.soup.focus.id();
      expect(
        id === undefined ? undefined : live.soup.items.get(id)?.original.id
      ).toBe('next');
    });

    it('asks the notice to keep the keyboard where it is on a click of Undo', async () => {
      await trashed();
      expect(undoAction().keepFocus).toBe(true);
    });

    it('gives the keyboard back when the trashed row was the only one', async () => {
      const live = liveListState(
        adapter,
        listed('trashed'),
        'trashed',
        (target) => listFocused(target?.entity.id)
      );
      await makeDeleteAction({ userId: () => ME }).executeWithSoup(
        listed('trashed'),
        live.soup
      );
      live.setItems([]);
      listFocused.mockClear();

      clickUndo();
      live.setItems(listed('trashed'));
      await vi.waitFor(() =>
        expect(mocks.restoreFocus).toHaveBeenLastCalledWith('trashed')
      );
      expect(live.soup.items.get(live.soup.focus.id()!)?.original.id).toBe(
        'trashed'
      );
      if (adapter === 'controller')
        expect(listFocused).toHaveBeenLastCalledWith('trashed');
    });

    it('leaves the list alone when the row it was moved to goes before the restore lands', async () => {
      const { setItems, focused, soup } = await trashed();

      clickUndo();
      await vi.waitFor(() => expect(mocks.restoreFocus).toHaveBeenCalled());
      soup.focus.set('top');
      // A refresh takes away the row the list was moved to.
      setItems(listed('next'));
      await Promise.resolve();
      setItems(listed('trashed', 'next'));
      await new Promise((resolve) => setTimeout(resolve, 10));
      expect(focused()).not.toBe('trashed');
    });

    it('leaves the keyboard where it went while the row was coming back', async () => {
      const { setItems, focused } = await trashed();
      const field = document.createElement('input');
      document.body.append(field);
      onTestFinished(() => field.remove());

      clickUndo();
      await vi.waitFor(() => expect(mocks.restoreFocus).toHaveBeenCalled());
      field.focus();
      setItems(listed(...ids));
      await new Promise((resolve) => setTimeout(resolve, 10));
      expect(focused()).toBe('next');
      expect(document.activeElement).toBe(field);
    });

    it('leaves the list where it was moved while the notice was up', async () => {
      const { setItems, focused, soup } = await trashed();
      soup.focus.set('top');
      listFocused.mockClear();

      clickUndo();
      setItems(listed(...ids));
      await new Promise((resolve) => setTimeout(resolve, 10));
      expect(focused()).toBe('top');
      // The list still gets the keyboard back, on the row it was moved to.
      expect(mocks.restoreFocus).toHaveBeenCalledTimes(1);
      if (adapter === 'controller')
        expect(listFocused.mock.calls).toEqual([['top']]);
    });
  }
);

describe('Mail reading pane after list Trash', () => {
  const listed = (...ids: string[]) =>
    ids.map((id) => entity('email', { id, linkId: 'link' }));
  const clickUndo = () =>
    (
      mocks.success.mock.calls.at(-1)![1] as {
        actions: { onClick: () => void }[];
      }
    ).actions[0].onClick();
  it.each([true, false])(
    'leaves a trashed reader and restores only row focus with successor=%s',
    async (hasNext) => {
      vi.useFakeTimers();
      onTestFinished(() => {
        vi.useRealTimers();
      });
      const { soup, shown, setItems, controller } = createRoot((dispose) => {
        onTestFinished(dispose);
        const initial = hasNext ? listed('trashed', 'next') : listed('trashed');
        const [items, setItems] = createSignal(initial);
        const [shown, setShown] = createSignal<string | undefined>('trashed');
        const controller = createListController({
          items,
          getKey: (item) => `row:${item.id}`,
        });
        controller.focus.set('row:trashed');
        const pane = createEmailOpenThread({
          shownThreadId: shown,
          rowIdOf: (id) =>
            items().some((item) => item.id === id) ? `row:${id}` : undefined,
          list: controller,
          focusList: () => {},
          openInPane: (item) => setShown(item.id),
          closePane: () => setShown(undefined),
        });
        const soup = toEntityActionListState({
          controller,
          getEntity: (item) => item,
          onFocus: (target) =>
            pane.actionMovedCursor(target?.entity, undefined),
          onEmailTrash: pane.trashed,
          restoreRowFocus: pane.restoreRowFocus,
        });
        return { soup, shown, setItems, controller };
      });
      mocks.trashEmails.mockImplementationOnce(() => {
        setItems(hasNext ? listed('next') : []);
        return { done: new Promise(() => {}), undo: vi.fn() };
      });
      await makeDeleteAction({ userId: () => ME }).executeWithSoup(
        listed('trashed'),
        soup
      );
      await vi.advanceTimersByTimeAsync(60);
      expect(shown()).toBe(hasNext ? 'next' : undefined);
      clickUndo();
      setItems(hasNext ? listed('trashed', 'next') : listed('trashed'));
      await vi.advanceTimersByTimeAsync(0);
      expect(controller.focus.key()).toBe('row:trashed');
      expect(shown()).toBe(hasNext ? 'next' : undefined);
    }
  );
});
