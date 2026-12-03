import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createSortState } from '../../next-soup/create-sort-state';
import type { CrmViewCommands } from '../context/view-commands';
import { createApplyCrmView } from './apply-view';

let dispose: (() => void) | undefined;
afterEach(() => dispose?.());

function setup() {
  return createRoot((cleanup) => {
    dispose = cleanup;
    const sort = createSortState(
      {
        name: { id: 'name', fn: () => 0 },
        updated_at: { id: 'updated_at', fn: () => 0 },
      },
      ['name']
    );
    sort.flip('name');
    const commands: CrmViewCommands = {
      setActiveTab: vi.fn(),
      replaceFilters: vi.fn(),
      replacePredicates: vi.fn(),
      setSearchText: vi.fn(),
      setGroupBy: vi.fn(),
      setSort: (ids) => sort.setAll(ids as ('name' | 'updated_at')[]),
      setStageFilter: vi.fn(),
      setOwnerFilter: vi.fn(),
    };
    const current = () =>
      sort.active().map(({ id, reversed }) => ({ id, reversed: !!reversed }));
    return { apply: createApplyCrmView(commands), commands, current };
  });
}

describe('applying a CRM view', () => {
  it('keeps the sort and its direction when a list is opened from the sidebar', () => {
    const { apply, commands, current } = setup();
    apply({ kind: 'crm', activeTab: 'people' }, { keepSort: true });
    expect(commands.setActiveTab).toHaveBeenCalledWith('people');
    expect(current()).toEqual([{ id: 'name', reversed: true }]);
  });

  it("applies a saved view's sort, or Last interaction when it names none", () => {
    const { apply, current } = setup();
    apply({ kind: 'crm', sort: ['updated_at'] });
    expect(current()).toEqual([{ id: 'updated_at', reversed: false }]);

    apply({ kind: 'crm', sort: ['name'] });
    expect(current()).toEqual([{ id: 'name', reversed: false }]);

    apply({ kind: 'crm' });
    expect(current()).toEqual([{ id: 'updated_at', reversed: false }]);
  });
});
