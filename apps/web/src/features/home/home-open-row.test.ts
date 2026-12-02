import { createListController } from '@app/components/list';
import type { EntityData } from '@entity';
import { createRoot } from 'solid-js';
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

/** Home's list with its open row wired as HomeList wires it. */
function createHomeList() {
  const list = createListController({
    items: () => rows,
    getKey: (row) => row.key,
    selection: { getKey: (row) => row.entity.id },
  });
  const focusedEntityId = () => list.focus.result()?.item.entity.id;
  const openRow = createHomeOpenRow(focusedEntityId);
  const actionState = toEntityActionListState({
    controller: list,
    getEntity: (row) => row.entity,
    openEntity: {
      id: openRow.id,
      refocus: () => {
        const row = rows.find((row) => row.entity.id === openRow.id());
        if (row) list.focus.set(row.key, { reason: 'programmatic' });
      },
    },
  });
  const preview = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'pointer' });
    openRow.previewed(id);
  };
  const focusActionRow = (id: string) => {
    openRow.pin();
    list.focus.set(rowKey(id), { reason: 'pointer', force: true });
  };
  return { list, openRow, actionState, preview, focusActionRow };
}

describe('createHomeOpenRow', () => {
  it('stays on the previewed entity while focus moves without a preview', () => {
    createRoot((dispose) => {
      const { list, openRow, preview, focusActionRow } = createHomeList();

      preview('yew');
      list.focus.set(rowKey('teak'), { reason: 'keyboard' });
      expect(openRow.id()).toBe('yew');

      focusActionRow('spruce');
      expect(openRow.id()).toBe('yew');

      openRow.previewed(undefined);
      expect(openRow.id()).toBeUndefined();
      dispose();
    });
  });

  it('follows focus until Home previews, and pins it before an action moves focus', () => {
    createRoot((dispose) => {
      const { list, openRow, focusActionRow } = createHomeList();

      list.focus.set(rowKey('yew'), { reason: 'restore' });
      expect(openRow.id()).toBe('yew');

      focusActionRow('teak');
      expect(openRow.id()).toBe('yew');
      dispose();
    });
  });

  it("keeps the preview a delayed arrow-key preview opened under a row's menu", () => {
    createRoot((dispose) => {
      const { list, openRow, actionState, preview, focusActionRow } =
        createHomeList();

      preview('yew');
      // An arrow key focuses Teak; its preview follows a moment later, after
      // Spruce's menu has taken focus.
      list.focus.set(rowKey('teak'), { reason: 'keyboard' });
      focusActionRow('spruce');
      openRow.previewed('teak');

      const marked = new Set(['spruce']);
      expect(movesOnWithout(actionState, marked)).toBe(false);
      stayOnOpenEntity(actionState, marked);
      expect(list.focus.key()).toBe(rowKey('teak'));

      expect(movesOnWithout(actionState, new Set(['teak']))).toBe(true);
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

      stayOnOpenEntity(actionState, new Set(['spruce']));
      expect(list.selection.isSelected(rowKey('spruce'))).toBe(false);
      dispose();
    });
  });
});
