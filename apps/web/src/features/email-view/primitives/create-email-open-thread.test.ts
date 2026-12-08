import { createListController } from '@app/components/list';
import type { EntityData } from '@entity';
import { createComputed, createRoot, createSignal, on } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// The real module reaches the query clients, which open websockets under jsdom.
vi.mock('@app/features/next-soup/actions/make-mark-done-action', () => ({
  canExecuteMarkDoneOnView: () => true,
}));

import { toEntityActionListState } from '../../next-soup/actions/entity-action-context';
import {
  movesOnWithout,
  stayOnOpenEntity,
} from '../../next-soup/actions/open-entity';
import { createEmailOpenThread } from './create-email-open-thread';

const THREADS = ['alder', 'birch', 'cedar', 'dogwood', 'elm', 'fir'];
// Mail keys its rows apart from the threads they show.
const rowKey = (id: string) => `row-${id}`;
const rows = THREADS.map((id) => ({
  key: rowKey(id),
  entity: { type: 'email', id, name: id } as EntityData,
}));
const entityOf = (id: string) => rows.find((row) => row.entity.id === id)!;

/**
 * Mail's list beside its reading pane, wired as EmailList wires it. The
 * helpers make the calls EmailList makes: `open` as a row opens in the pane,
 * `navigate` as an arrow key moves the cursor, `focusActionRow` as a menu,
 * hover action or swipe takes the cursor, and `moveOn` as an action moves
 * the cursor past the rows it took.
 */
function createMailList() {
  const [shown, setShown] = createSignal<string>();
  const [hasPane, setHasPane] = createSignal(true);
  const [visibleRows, setRows] = createSignal(rows);
  const openInPane = vi.fn((entity: EntityData) => setShown(entity.id));
  const list = createListController({
    items: visibleRows,
    getKey: (row) => row.key,
    selection: { getKey: (row) => row.entity.id },
  });
  const paneThread = createEmailOpenThread({
    shownThreadId: () => (hasPane() ? shown() : undefined),
    rowIdOf: (threadId) =>
      visibleRows().find((row) => row.entity.id === threadId)?.key,
    list,
    focusList: () => {},
    openInPane,
    closePane: () => setShown(undefined),
  });
  let previousCursorId: string | undefined;
  createComputed(
    on(
      () => list.focus.result()?.item.entity.id,
      (_id, previous) => {
        previousCursorId = previous;
      }
    )
  );
  const actionState = toEntityActionListState({
    controller: list,
    getEntity: (row) => row.entity,
    onFocus: (target) =>
      paneThread.actionMovedCursor(target?.entity, previousCursorId),
    onEmailTrash: paneThread.trashed,
    restoreRowFocus: paneThread.restoreRowFocus,
    openEntity: paneThread.openEntity,
  });
  const open = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'pointer' });
    list.selection.setAnchor(rowKey(id));
    setShown(id);
  };
  const navigate = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'keyboard' });
    paneThread.followInPane(entityOf(id).entity);
  };
  const select = (...ids: string[]) => {
    for (const id of ids) list.selection.toggle(rowKey(id));
  };
  const focusActionRow = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'pointer', force: true });
    list.selection.setAnchor(rowKey(id));
  };
  const moveOn = (id: string) => actionState.focus.set(rowKey(id));
  const selectedIds = () =>
    list.selection
      .items()
      .map((row) => row.entity.id)
      .sort();
  return {
    list,
    paneThread,
    actionState,
    openInPane,
    shown,
    setShown,
    setHasPane,
    setRows,
    open,
    navigate,
    select,
    focusActionRow,
    moveOn,
    selectedIds,
    openId: () => paneThread.openEntity()?.id,
  };
}

describe('createEmailOpenThread', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('keeps the open thread, its row and the selection when another thread is marked done', () => {
    createRoot((dispose) => {
      const { list, actionState, open, select, focusActionRow, selectedIds } =
        createMailList();

      open('alder');
      select('cedar', 'dogwood');
      focusActionRow('fir');

      const marked = new Set(['fir']);
      expect(movesOnWithout(actionState, marked)).toBe(false);
      stayOnOpenEntity(actionState, marked);
      expect(list.focus.key()).toBe(rowKey('alder'));
      expect(list.selection.anchor()).toBe(rowKey('alder'));
      expect(selectedIds()).toEqual(['cedar', 'dogwood']);
      dispose();
    });
  });

  it('clears a selection it marks done and keeps the open thread', () => {
    createRoot((dispose) => {
      const { list, actionState, open, select, selectedIds } = createMailList();

      open('alder');
      select('cedar', 'dogwood');

      const marked = new Set(['cedar', 'dogwood']);
      expect(movesOnWithout(actionState, marked)).toBe(false);
      stayOnOpenEntity(actionState, marked);
      expect(list.focus.key()).toBe(rowKey('alder'));
      expect(selectedIds()).toEqual([]);
      dispose();
    });
  });

  it('moves on when the open thread is marked done, and the pane follows', () => {
    createRoot((dispose) => {
      const { actionState, openInPane, shown, open, select, moveOn } =
        createMailList();

      open('alder');
      select('cedar');
      expect(movesOnWithout(actionState, new Set(['alder']))).toBe(true);
      expect(movesOnWithout(actionState, new Set(['alder', 'cedar']))).toBe(
        true
      );

      moveOn('birch');
      vi.advanceTimersByTime(60);
      expect(openInPane).toHaveBeenCalledOnce();
      expect(shown()).toBe('birch');
      dispose();
    });
  });

  it.each([
    { name: 'middle row', opened: 'birch', removed: ['birch'], next: 'cedar' },
    { name: 'last row', opened: 'fir', removed: ['fir'], next: 'elm' },
    {
      name: 'selected rows',
      opened: 'birch',
      removed: ['birch', 'cedar'],
      next: 'dogwood',
    },
  ])(
    'follows after the $name disappears before the action advances the cursor',
    ({ opened, removed, next }) => {
      createRoot((dispose) => {
        const { open, setRows, moveOn, shown, actionState } = createMailList();
        open(opened);
        setRows(rows.filter((row) => !removed.includes(row.entity.id)));
        moveOn(next);
        actionState.onEmailTrash?.(new Set(removed), entityOf(next).entity);
        vi.advanceTimersByTime(60);
        expect(shown()).toBe(next);
        dispose();
      });
    }
  );

  it('keeps another open thread when an action row disappears before the cursor advances', () => {
    createRoot((dispose) => {
      const { open, focusActionRow, setRows, moveOn, shown, actionState } =
        createMailList();
      open('alder');
      focusActionRow('cedar');
      setRows(rows.filter((row) => row.entity.id !== 'cedar'));
      moveOn('dogwood');
      actionState.onEmailTrash?.(
        new Set(['cedar']),
        entityOf('dogwood').entity
      );
      vi.advanceTimersByTime(60);
      expect(shown()).toBe('alder');
      dispose();
    });
  });

  it('moves past successive trashed rows before the pane follows', () => {
    createRoot((dispose) => {
      const { open, setRows, moveOn, shown, actionState } = createMailList();
      open('alder');
      setRows(rows.filter((row) => row.entity.id !== 'alder'));
      moveOn('birch');
      actionState.onEmailTrash?.(new Set(['alder']), entityOf('birch').entity);
      setRows(
        rows.filter((row) => !['alder', 'birch'].includes(row.entity.id))
      );
      moveOn('cedar');
      actionState.onEmailTrash?.(new Set(['birch']), entityOf('cedar').entity);
      vi.advanceTimersByTime(60);
      expect(shown()).toBe('cedar');
      dispose();
    });
  });

  it('cancels a pending follow when another row is trashed', () => {
    createRoot((dispose) => {
      const { open, navigate, shown, actionState } = createMailList();
      open('alder');
      navigate('birch');
      actionState.onEmailTrash?.(new Set(['birch']), entityOf('cedar').entity);
      vi.advanceTimersByTime(60);
      expect(shown()).toBe('alder');
      dispose();
    });
  });

  it('clears the only trashed thread and restores its row without reopening the pane', () => {
    createRoot((dispose) => {
      const { open, setRows, shown, actionState, list } = createMailList();
      setRows([entityOf('alder')]);
      open('alder');
      setRows([]);
      actionState.onEmailTrash?.(new Set(['alder']), undefined);
      vi.advanceTimersByTime(60);
      expect(shown()).toBeUndefined();
      setRows([entityOf('alder')]);
      actionState.restoreRowFocus?.(rowKey('alder'));
      vi.advanceTimersByTime(60);
      expect(list.focus.key()).toBe(rowKey('alder'));
      expect(shown()).toBeUndefined();
      dispose();
    });
  });

  it('restores a trashed row without replacing the successor in the pane', () => {
    createRoot((dispose) => {
      const { open, setRows, moveOn, shown, actionState, list } =
        createMailList();
      open('birch');
      setRows(rows.filter((row) => row.entity.id !== 'birch'));
      moveOn('cedar');
      actionState.onEmailTrash?.(new Set(['birch']), entityOf('cedar').entity);
      vi.advanceTimersByTime(60);
      expect(shown()).toBe('cedar');
      setRows(rows);
      actionState.restoreRowFocus?.(rowKey('birch'));
      vi.advanceTimersByTime(60);
      expect(list.focus.key()).toBe(rowKey('birch'));
      expect(shown()).toBe('cedar');
      dispose();
    });
  });

  it('leaves the pane when an action moves on from another thread', () => {
    createRoot((dispose) => {
      const { openInPane, shown, setShown, focusActionRow, moveOn, openId } =
        createMailList();

      // A thread the list doesn't show: nothing is open for actions.
      setShown('larch');
      expect(openId()).toBeUndefined();
      focusActionRow('cedar');
      moveOn('dogwood');
      vi.advanceTimersByTime(60);
      expect(openInPane).not.toHaveBeenCalled();
      expect(shown()).toBe('larch');
      dispose();
    });
  });

  it('marks an arrowed thread before the pane follows it, then follows the next', () => {
    createRoot((dispose) => {
      const { actionState, openInPane, shown, open, navigate, moveOn, openId } =
        createMailList();

      open('alder');
      navigate('birch');
      expect(openId()).toBeUndefined();
      expect(movesOnWithout(actionState, new Set(['birch']))).toBe(true);

      moveOn('cedar');
      vi.advanceTimersByTime(60);
      expect(openInPane).toHaveBeenCalledOnce();
      expect(shown()).toBe('cedar');
      dispose();
    });
  });

  it('follows the cursor when the open thread and the next are marked back to back', () => {
    createRoot((dispose) => {
      const { actionState, openInPane, shown, open, moveOn } = createMailList();

      open('alder');
      moveOn('birch');
      expect(movesOnWithout(actionState, new Set(['birch']))).toBe(true);
      moveOn('cedar');
      vi.advanceTimersByTime(60);
      expect(openInPane).toHaveBeenCalledOnce();
      expect(shown()).toBe('cedar');
      dispose();
    });
  });

  it('keeps the pane on its thread when an undo brings the cursor back to it', () => {
    createRoot((dispose) => {
      const { openInPane, shown, open, moveOn } = createMailList();

      open('alder');
      moveOn('birch');
      moveOn('alder');
      vi.advanceTimersByTime(60);
      expect(openInPane).not.toHaveBeenCalled();
      expect(shown()).toBe('alder');
      dispose();
    });
  });

  it('opens nothing when an action leaves no row under the cursor', () => {
    createRoot((dispose) => {
      const { actionState, openInPane, shown, open, navigate } =
        createMailList();

      open('alder');
      navigate('birch');
      actionState.focus.set(undefined);
      vi.advanceTimersByTime(60);
      expect(openInPane).not.toHaveBeenCalled();
      expect(shown()).toBe('alder');
      dispose();
    });
  });

  it('keeps a row opened before the pane follows the cursor', () => {
    createRoot((dispose) => {
      const { paneThread, openInPane, shown, open, navigate } =
        createMailList();

      open('alder');
      navigate('birch');
      paneThread.cancelFollow();
      open('dogwood');
      vi.advanceTimersByTime(60);
      expect(openInPane).not.toHaveBeenCalled();
      expect(shown()).toBe('dogwood');
      dispose();
    });
  });

  it('has no open thread without a reading pane, or when the list lacks its row', () => {
    createRoot((dispose) => {
      const { setShown, setHasPane, openId } = createMailList();

      setShown('alder');
      expect(openId()).toBe('alder');

      setShown('larch');
      expect(openId()).toBeUndefined();

      setShown('alder');
      setHasPane(false);
      expect(openId()).toBeUndefined();
      dispose();
    });
  });
});
