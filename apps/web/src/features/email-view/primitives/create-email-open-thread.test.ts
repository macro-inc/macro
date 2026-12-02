import { createListController } from '@app/components/list';
import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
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
 * Mail's list beside its reading pane. The helpers make the calls EmailList
 * makes: `open` as a row opens in the pane, `navigate` as a keyboard move
 * schedules the pane to follow, `focusActionRow` as a menu, hover action or
 * swipe takes focus.
 */
function createMailList() {
  const [shown, setShown] = createSignal<string>();
  const [hasPane, setHasPane] = createSignal(true);
  const openInPane = vi.fn((entity: EntityData) => setShown(entity.id));
  const list = createListController({
    items: () => rows,
    getKey: (row) => row.key,
    selection: { getKey: (row) => row.entity.id },
  });
  const paneThread = createEmailOpenThread({
    shownThreadId: () => (hasPane() ? shown() : undefined),
    rowIdOf: (threadId) => rows.find((row) => row.entity.id === threadId)?.key,
    focusRow: (rowId) =>
      list.focus.set(rowId, { reason: 'programmatic', force: true }),
    openInPane,
  });
  const actionState = toEntityActionListState({
    controller: list,
    getEntity: (row) => row.entity,
    onFocus: () => paneThread.cancelFollow(),
    openEntity: paneThread.openEntity,
  });
  const open = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'pointer' });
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
    setShown,
    setHasPane,
    open,
    navigate,
    select,
    focusActionRow,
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

  it('keeps the open thread and the selection when another thread is marked done', () => {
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
      expect(selectedIds()).toEqual(['cedar', 'dogwood']);
      dispose();
    });
  });

  it('moves on when the open thread is marked done', () => {
    createRoot((dispose) => {
      const { actionState, open, select, focusActionRow } = createMailList();

      open('alder');
      select('cedar', 'dogwood');
      focusActionRow('alder');

      expect(movesOnWithout(actionState, new Set(['alder']))).toBe(true);
      expect(
        movesOnWithout(actionState, new Set(['alder', 'cedar', 'dogwood']))
      ).toBe(true);
      dispose();
    });
  });

  it('clears the selection it marks done and keeps the open thread', () => {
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

  it('moves on from focus while the pane is due to follow a keyboard move', () => {
    createRoot((dispose) => {
      const { actionState, openInPane, open, navigate, openId } =
        createMailList();

      open('alder');
      navigate('birch');
      expect(openId()).toBeUndefined();
      expect(movesOnWithout(actionState, new Set(['birch']))).toBe(true);

      vi.advanceTimersByTime(60);
      expect(openInPane).toHaveBeenCalledWith(entityOf('birch').entity);
      expect(openId()).toBe('birch');
      dispose();
    });
  });

  it('never opens the row a keyboard move was opening once an action moves focus', () => {
    createRoot((dispose) => {
      const { list, actionState, openInPane, open, navigate, openId } =
        createMailList();

      open('alder');
      navigate('birch');
      actionState.focus.set(rowKey('cedar'));
      expect(list.focus.key()).toBe(rowKey('cedar'));

      vi.advanceTimersByTime(60);
      expect(openInPane).not.toHaveBeenCalled();
      expect(openId()).toBe('alder');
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
