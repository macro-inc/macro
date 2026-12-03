import type { EntityData } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  createDriveActiveSelection,
  createDriveBrowseState,
} from './drive-browse-state';

const row = (id: string) => ({
  id,
  entity: { id, type: 'document', name: id } as EntityData,
});

function setup(ids: string[]) {
  return createRoot((dispose) => {
    const [rows, setRows] = createSignal(ids.map(row));
    const [scope, setScope] = createSignal<object>({});
    const browse = createDriveBrowseState({ scope, rows });
    return { browse, setRows, setScope, dispose };
  });
}

describe('createDriveBrowseState', () => {
  it('starts selection, expansion and groups over when the scope changes', () => {
    const view = setup(['a', 'b']);
    view.browse.toggleSelected('a');
    view.browse.toggleExpanded('b');
    view.browse.toggleGroup('shared:team');
    view.browse.setKeyboardNav(true);
    expect(view.browse.selectedIds()).toEqual(['a']);
    expect(view.browse.isGroupExpanded('shared:team')).toBe(false);

    view.setScope({});
    expect(view.browse.hasSelection()).toBe(false);
    expect(view.browse.anchorId()).toBeUndefined();
    expect(view.browse.isExpanded('b')).toBe(false);
    expect(view.browse.isGroupExpanded('shared:team')).toBe(true);
    expect(view.browse.keyboardNav()).toBe(false);
    view.dispose();
  });

  it('focuses the first row until another is focused, and while it is gone', () => {
    const view = setup(['a', 'b', 'c']);
    expect(view.browse.focusedId()).toBe('a');
    view.browse.focus('c');
    expect(view.browse.focusedId()).toBe('c');

    view.setRows(['a', 'b'].map(row));
    expect(view.browse.focusedId()).toBe('a');
    view.setRows([]);
    expect(view.browse.focusedId()).toBeUndefined();
    view.dispose();
  });

  it('adds a range without moving the anchor, and lists selected rows in order', () => {
    const view = setup(['a', 'b', 'c', 'd']);
    view.browse.toggleSelected('d');
    expect(view.browse.selectRange('d', 'b')).toBe(true);
    expect(view.browse.anchorId()).toBe('d');
    expect(view.browse.selectedEntities().map((entity) => entity.id)).toEqual([
      'b',
      'c',
      'd',
    ]);
    expect(view.browse.selectRange('d', 'missing')).toBe(false);

    // A selected row that leaves the screen is not part of the selection.
    view.setRows(['a', 'b'].map(row));
    expect(view.browse.selectedEntities().map((entity) => entity.id)).toEqual([
      'b',
    ]);
    view.dispose();
  });
});

describe('createDriveActiveSelection', () => {
  it('reads the registered view until it unregisters', () => {
    createRoot((dispose) => {
      const active = createDriveActiveSelection();
      expect(active.selectedEntities()).toEqual([]);

      const [entities, setEntities] = createSignal<EntityData[]>([]);
      let cleared = 0;
      const unregister = active.registerSelection({
        entities,
        clear: () => {
          cleared += 1;
        },
      });
      setEntities([row('a').entity]);
      expect(active.selectedEntities().map((entity) => entity.id)).toEqual([
        'a',
      ]);
      active.clearActiveSelection();
      expect(cleared).toBe(1);

      unregister();
      expect(active.selectedEntities()).toEqual([]);
      active.clearActiveSelection();
      expect(cleared).toBe(1);
      dispose();
    });
  });
});
