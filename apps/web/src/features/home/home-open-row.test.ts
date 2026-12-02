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

// Fir is a second thread of Yew's channel, so both open the same preview.
const channelOf: Record<string, string> = {
  yew: 'grove',
  teak: 'deck',
  spruce: 'ridge',
  fir: 'grove',
};
// Home keys its rows by notification occurrence, not by entity.
const rows = Object.keys(channelOf).map((id) => ({
  key: `notification-${id}`,
  entity: { type: 'channel_thread', id } as EntityData,
}));
const rowKey = (id: string) => `notification-${id}`;
const previewKeyOf = (id: string) => `channel:${channelOf[id]}`;
const previewed = (id: string) => ({ id, previewKey: previewKeyOf(id) });

/**
 * Home's list, its open row, and the preview its host shows. The helpers make
 * the calls HomeList makes: `preview` as a row opens and the host shows it,
 * `navigate` as a keyboard move schedules its delayed preview and `lands` as
 * that preview shows, `focusActionRow` as a menu or swipe takes focus.
 */
function createHomeList() {
  const [shown, setShown] = createSignal<string>();
  const [beside, setBeside] = createSignal(true);
  const list = createListController({
    items: () => rows,
    getKey: (row) => row.key,
    selection: { getKey: (row) => row.entity.id },
  });
  const openRow = createHomeOpenRow({
    shownPreviewKey: () => (beside() ? shown() : undefined),
    focusedEntity: () => {
      const id = list.focus.result()?.item.entity.id;
      return id === undefined ? undefined : previewed(id);
    },
    entityShowing: (previewKey) => {
      const showing = rows.filter(
        (row) => previewKeyOf(row.entity.id) === previewKey
      );
      return showing.length === 1 ? previewed(showing[0].entity.id) : undefined;
    },
    rowIdOf: (entityId) => rowKey(entityId),
    list,
    focusList: () => {},
  });
  const actionState = toEntityActionListState({
    controller: list,
    getEntity: (row) => row.entity,
    openEntity: openRow.openEntity,
  });
  const lands = (id: string) => {
    openRow.previewed(previewed(id));
    setShown(previewKeyOf(id));
  };
  const preview = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'pointer' });
    lands(id);
  };
  const navigate = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'keyboard' });
    openRow.setPreviewDue(true);
  };
  /** The host refuses to preview `id`, as when another split shows it. */
  const refused = (id: string) => {
    list.focus.set(rowKey(id), { reason: 'pointer' });
    openRow.previewed(previewed(id));
  };
  const focusActionRow = (id: string) => {
    openRow.pin();
    list.focus.set(rowKey(id), { reason: 'pointer', force: true });
    list.selection.setAnchor(rowKey(id));
  };
  const openId = () => openRow.openEntity()?.id;
  return {
    list,
    openRow,
    actionState,
    setShown,
    setBeside,
    lands,
    preview,
    navigate,
    refused,
    focusActionRow,
    openId,
  };
}

describe('createHomeOpenRow', () => {
  it('stays on the previewed entity while an action moves focus', () => {
    createRoot((dispose) => {
      const { list, actionState, preview, focusActionRow, openId } =
        createHomeList();

      preview('yew');
      focusActionRow('spruce');
      expect(openId()).toBe('yew');

      const marked = new Set(['spruce']);
      expect(movesOnWithout(actionState, marked)).toBe(false);
      stayOnOpenEntity(actionState, marked);
      expect(list.focus.key()).toBe(rowKey('yew'));
      dispose();
    });
  });

  it('extends a Shift selection from the open row after another row is marked done', () => {
    createRoot((dispose) => {
      const { list, actionState, preview, focusActionRow } = createHomeList();

      preview('yew');
      focusActionRow('spruce');
      stayOnOpenEntity(actionState, new Set(['spruce']));
      expect(list.selection.anchor()).toBe(rowKey('yew'));

      list.selection.extendRange(rowKey('teak'), true);
      expect(list.selection.isSelected(rowKey('yew'))).toBe(true);
      expect(list.selection.isSelected(rowKey('teak'))).toBe(true);
      expect(list.selection.isSelected(rowKey('spruce'))).toBe(false);
      dispose();
    });
  });

  it('follows focus until Home previews, and pins it before an action moves focus', () => {
    createRoot((dispose) => {
      const { list, setShown, focusActionRow, openId } = createHomeList();

      // A preview restored with the page, and the focus restored beside it.
      setShown(previewKeyOf('yew'));
      list.focus.set(rowKey('yew'), { reason: 'restore' });
      expect(openId()).toBe('yew');

      focusActionRow('fir');
      expect(openId()).toBe('yew');
      dispose();
    });
  });

  it('keeps the open row when another row of its channel is marked done', () => {
    createRoot((dispose) => {
      const { list, actionState, preview, focusActionRow, openId } =
        createHomeList();

      preview('yew');
      focusActionRow('fir');
      expect(openId()).toBe('yew');

      const marked = new Set(['fir']);
      expect(movesOnWithout(actionState, marked)).toBe(false);
      stayOnOpenEntity(actionState, marked);
      expect(list.focus.key()).toBe(rowKey('yew'));
      dispose();
    });
  });

  it("moves on as before while a keyboard move's preview is due", () => {
    createRoot((dispose) => {
      const { actionState, openRow, preview, navigate, lands, openId } =
        createHomeList();

      preview('yew');
      navigate('teak');
      expect(openId()).toBeUndefined();
      expect(movesOnWithout(actionState, new Set(['teak']))).toBe(true);

      lands('teak');
      expect(openId()).toBe('teak');

      // An action moved the keyboard on before the move's preview was due:
      // Home drops that preview and Yew stays open.
      preview('yew');
      navigate('teak');
      openRow.setPreviewDue(false);
      expect(openId()).toBe('yew');
      dispose();
    });
  });

  it('takes the row that opens what the preview shows when the host refused another', () => {
    createRoot((dispose) => {
      const { actionState, preview, refused, focusActionRow, openId } =
        createHomeList();

      preview('spruce');
      refused('teak');
      expect(openId()).toBe('spruce');

      focusActionRow('teak');
      expect(movesOnWithout(actionState, new Set(['teak']))).toBe(false);
      expect(openId()).toBe('spruce');
      dispose();
    });
  });

  it('takes the focused row, else the one row, that opens what split Back shows', () => {
    createRoot((dispose) => {
      const { list, setShown, preview, openId } = createHomeList();

      preview('yew');
      setShown(previewKeyOf('teak'));
      list.focus.set(rowKey('teak'), { reason: 'pointer' });
      expect(openId()).toBe('teak');

      list.focus.set(rowKey('yew'), { reason: 'pointer' });
      setShown(previewKeyOf('spruce'));
      expect(openId()).toBe('spruce');

      setShown('document:elsewhere');
      expect(openId()).toBeUndefined();
      dispose();
    });
  });

  it('moves on as before when the preview shows a channel several unrecorded rows open', () => {
    createRoot((dispose) => {
      const { actionState, preview, refused, openId } = createHomeList();

      preview('fir');
      refused('teak');
      expect(openId()).toBeUndefined();
      expect(movesOnWithout(actionState, new Set(['teak']))).toBe(true);
      dispose();
    });
  });

  it('shows nothing open without a preview beside the list', () => {
    createRoot((dispose) => {
      const { setBeside, setShown, preview, openId } = createHomeList();

      preview('yew');
      setBeside(false);
      expect(openId()).toBeUndefined();

      setBeside(true);
      setShown(undefined);
      expect(openId()).toBeUndefined();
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
