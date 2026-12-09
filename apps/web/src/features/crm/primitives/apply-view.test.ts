import type { EntityData } from '@entity';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SavedSortEntry } from '../../next-soup/create-sort-state';
import { createSortState } from '../../next-soup/create-sort-state';
import {
  type FilterContext,
  SOUP_FILTERS,
} from '../../next-soup/filters/configs';
import { createPredicatesStore } from '../../next-soup/filters/filter-store/predicates-store';
import type { CrmViewCommands } from '../context/view-commands';
import { isCrmViewConfig } from '../core/saved-view';
import {
  decodeCrmViewParam,
  encodeCrmViewParam,
} from '../queries/saved-view-codec';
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
    const predicates = createPredicatesStore<
      EntityData,
      FilterContext,
      (typeof SOUP_FILTERS)[number],
      string
    >({ configs: SOUP_FILTERS });
    const commands: CrmViewCommands = {
      setActiveTab: vi.fn(),
      replaceFilters: vi.fn(),
      replacePredicates: predicates.set,
      setSearchText: vi.fn(),
      setSort: (entries) =>
        sort.setAll(entries as SavedSortEntry<'name' | 'updated_at'>[]),
    };
    const current = () =>
      sort.active().map(({ id, reversed }) => ({ id, reversed: !!reversed }));
    return {
      apply: createApplyCrmView(commands),
      commands,
      current,
      predicates,
    };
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

  it('restores reversed sort direction from saved views and share links, and rejects malformed sort entries', () => {
    const { apply, current } = setup();
    apply({ kind: 'crm', sort: ['updated_at'] });
    expect(current()).toEqual([{ id: 'updated_at', reversed: false }]);

    const encoded = encodeCrmViewParam({
      kind: 'crm',
      sort: [{ id: 'name', reversed: true }],
    });
    const decoded = decodeCrmViewParam(encoded);
    if (!decoded) throw new Error('reversed saved view rejected');
    apply(decoded);
    expect(current()).toEqual([{ id: 'name', reversed: true }]);

    expect(isCrmViewConfig({ kind: 'crm', sort: ['name'] })).toBe(true);
    expect(
      isCrmViewConfig({ kind: 'crm', sort: [{ id: 'name', reversed: true }] })
    ).toBe(true);
    expect(
      isCrmViewConfig({ kind: 'crm', sort: [{ id: 'name', reversed: 'yes' }] })
    ).toBe(false);
    expect(isCrmViewConfig({ kind: 'crm', sort: [123] })).toBe(false);
  });

  it('opens a view saved with the Stage and Owner filters, without them', () => {
    const { apply, predicates } = setup();
    const saved: unknown = {
      kind: 'crm',
      clientFilters: {
        and: ['crm-company-active', 'company-stage', 'company-owner'],
      },
      groupBy: 'property:00000001-0000-0000-0000-000000000010',
      stageFilter: ['lead'],
      ownerFilter: ['macro|owner@example.com'],
    };
    if (!isCrmViewConfig(saved)) throw new Error('saved view rejected');
    apply(saved);
    expect(predicates.andIds()).toEqual(['crm-company-active']);
  });
});
