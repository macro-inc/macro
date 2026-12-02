import { createListController } from '@app/components/list';
import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

// The real module reaches the query clients, which open websockets under jsdom.
vi.mock('@app/features/next-soup/actions/make-mark-done-action', () => ({
  canExecuteMarkDoneOnView: () => true,
}));

import { toEntityActionListState } from '../next-soup/actions/entity-action-context';
import {
  movesOnWithout,
  stayOnOpenEntity,
} from '../next-soup/actions/open-entity';
import { createHomeOpenRow } from './home-open-row';

const names = ['yew', 'teak', 'spruce'];
// Home keys its rows by notification occurrence, not by entity.
const rows = names.map((id) => ({
  key: `notification-${id}`,
  entity: { type: 'channel', id } as EntityData,
}));
const rowKey = (id: string) => `notification-${id}`;

/**
 * Home's list and its open row. The helpers make the calls HomeList makes:
 * `preview` as a row opens, `navigate` as a keyboard move schedules its
 * delayed preview, `focusActionRow` as a menu or swipe takes focus.
 */
function createHomeList() {
  const [hasPreview, setHasPreview] = createSignal(true);
  const list = createListController({
    items: () => rows,
    getKey: (row) => row.key,
    selection: { getKey: (row) => row.entity.id },
  });
  const openRow = createHomeOpenRow({
    hasPreview,
    focusedEntityId: () => list.focus.result()?.item.entity.id,
    focusEntityRow: (entityId) =>
      list.focus.set(rowKey(entityId), { reason: 'programmatic' }),
  });
  const actionState = toEntityActionListState({
    controller: list,
    getEntity: (row) => row.entity,
    openEntity: openRow.openEntity,
  });
  const preview = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'pointer' });
    openRow.previewed(id);
  };
  const navigate = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'keyboard' });
    openRow.previewed(id);
  };
  const focusActionRow = (id: string) => {
    openRow.pin();
    list.focus.set(rowKey(id), { reason: 'pointer', force: true });
  };
  const openId = () => openRow.openEntity()?.id;
  return {
    list,
    openRow,
    actionState,
    setHasPreview,
    preview,
    navigate,
    focusActionRow,
    openId,
  };
}

describe('createHomeOpenRow', () => {
  it('stays on the previewed entity while an action moves focus', () => {
    createRoot((dispose) => {
      const { openRow, preview, focusActionRow, openId } = createHomeList();

      preview('yew');
      focusActionRow('spruce');
      expect(openId()).toBe('yew');

      openRow.previewed(undefined);
      expect(openId()).toBeUndefined();
      dispose();
    });
  });

  it('follows focus until Home previews, and pins it before an action moves focus', () => {
    createRoot((dispose) => {
      const { list, focusActionRow, openId } = createHomeList();

      list.focus.set(rowKey('yew'), { reason: 'restore' });
      expect(openId()).toBe('yew');

      focusActionRow('teak');
      expect(openId()).toBe('yew');
      dispose();
    });
  });

  it('shows nothing open without a preview, and pins nothing then', () => {
    createRoot((dispose) => {
      const { list, actionState, setHasPreview, focusActionRow, openId } =
        createHomeList();

      setHasPreview(false);
      list.focus.set(rowKey('yew'), { reason: 'keyboard' });
      focusActionRow('teak');
      expect(openId()).toBeUndefined();
      expect(movesOnWithout(actionState, new Set(['spruce']))).toBe(true);

      setHasPreview(true);
      expect(openId()).toBe('teak');
      dispose();
    });
  });

  it('moves on when a keyboard move is marked done before its preview lands', () => {
    createRoot((dispose) => {
      const { actionState, preview, navigate } = createHomeList();

      preview('yew');
      navigate('teak');
      expect(movesOnWithout(actionState, new Set(['teak']))).toBe(true);
      expect(movesOnWithout(actionState, new Set(['yew']))).toBe(false);
      dispose();
    });
  });

  it("keeps a keyboard move's preview when a row's menu marks another row done", () => {
    createRoot((dispose) => {
      const { list, actionState, preview, navigate, focusActionRow } =
        createHomeList();

      preview('yew');
      // An arrow key focuses Teak; its preview is still on its way when
      // Spruce's menu takes focus.
      navigate('teak');
      focusActionRow('spruce');

      const marked = new Set(['spruce']);
      expect(movesOnWithout(actionState, marked)).toBe(false);
      stayOnOpenEntity(actionState, marked);
      expect(list.focus.key()).toBe(rowKey('teak'));
      dispose();
    });
  });

  it('keeps a selection the done leaves alone', () => {
    createRoot((dispose) => {
      const { list, actionState, preview, focusActionRow } = createHomeList();

      preview('yew');
      list.selection.select(rowKey('spruce'));
      focusActionRow('teak');
      stayOnOpenEntity(actionState, new Set(['teak']));
      expect(list.selection.isSelected(rowKey('spruce'))).toBe(true);
      expect(list.focus.key()).toBe(rowKey('yew'));

      stayOnOpenEntity(actionState, new Set(['spruce']));
      expect(list.selection.isSelected(rowKey('spruce'))).toBe(false);
      dispose();
    });
  });
});
