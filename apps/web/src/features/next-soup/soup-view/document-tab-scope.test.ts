import type { EntityData } from '@entity';
import { describe, expect, it, vi } from 'vitest';
import {
  compileGraphqlFilters,
  compileGraphqlFilterTrees,
  defineQueryFilters,
  groupedSoupInputFromTrees,
  type QueryState,
  queryStateFrom,
  soupInputFromTrees,
} from '../filters/filter-store';
import { createQueryStore } from '../filters/filter-store/query-store';
import {
  applyDocumentTabScope,
  withDocumentTabEntityScope,
} from './document-tab-scope';

const ME = 'macro|me@example.com';
const OTHER = 'macro|other@example.com';
const NIL = '00000000-0000-0000-0000-000000000000';
const options = { limit: 100, sort: { method: 'UPDATED_AT' as const } };

const owner = (id: string) => ({ literal: { owner: id } });
const notOwner = (id: string) => ({ not: owner(id) });
const both = (left: unknown, right: unknown) => ({ and: { left, right } });
const either = (left: unknown, right: unknown) => ({ or: { left, right } });

const documentFilter = (state: QueryState) =>
  compileGraphqlFilters(state).documentFilter;

function sharedStore() {
  return createQueryStore({
    initial: defineQueryFilters({ exclude: { documentOwnerId: [ME] } }),
  });
}

function sharedState(store: ReturnType<typeof sharedStore>) {
  return applyDocumentTabScope(store.state, 'shared', ME);
}

describe('Shared Files cache admission scope', () => {
  const document = (ownerId: string) =>
    ({ type: 'document', id: 'doc', name: 'Doc', ownerId }) as EntityData;

  it('keeps cached query scope fixed after tab or viewer changes', () => {
    let tab = 'shared';
    let viewer = ME;
    const shared = withDocumentTabEntityScope(tab, viewer, () => true);
    tab = 'owned';
    viewer = OTHER;
    expect(shared(document(ME))).toBe(false);
    expect(shared(document(OTHER))).toBe(true);
    expect(
      withDocumentTabEntityScope(tab, viewer, () => true)(document(ME))
    ).toBe(true);
  });

  it('does not replace the downstream membership filter or filter non-document ownership', () => {
    const downstream = vi.fn(() => false);
    const filter = withDocumentTabEntityScope('shared', ME, downstream);
    const otherDocument = document(OTHER);
    expect(filter(otherDocument)).toBe(false);
    expect(downstream).toHaveBeenCalledWith(otherDocument);
    downstream.mockReturnValue(true);
    const project = {
      type: 'project',
      id: 'folder',
      name: 'Folder',
      ownerId: ME,
    } as EntityData;
    expect(filter(project)).toBe(true);
    expect(downstream).toHaveBeenCalledWith(project);
    expect(
      withDocumentTabEntityScope('shared', undefined, downstream)(project)
    ).toBe(true);
  });

  it('leaves admission for other tabs and non-Files queries unchanged', () => {
    const downstream = vi.fn(() => true);
    for (const tab of ['owned', 'attachments', 'folders', 'all', undefined]) {
      expect(withDocumentTabEntityScope(tab, undefined, downstream)).toBe(
        downstream
      );
    }
  });
});

describe('Shared Files request scope', () => {
  it('ANDs Created by me with non-ownership in flat and grouped requests', () => {
    const store = sharedStore();
    store.set({ include: { documentOwnerId: [ME] } });
    const trees = compileGraphqlFilterTrees(sharedState(store));
    const expected = both(owner(ME), notOwner(ME));
    expect(
      soupInputFromTrees(trees, options).initial.filters?.documentFilter
    ).toEqual(expected);
    expect(
      groupedSoupInputFromTrees(trees, { type: 'entity_type' }, options).filters
        ?.documentFilter
    ).toEqual(expected);
  });

  it('keeps the exclusion with a mixed creator selection and restores it after clearing', () => {
    const store = sharedStore();
    store.set({ include: { documentOwnerId: [ME, OTHER] } });
    expect(documentFilter(sharedState(store))).toEqual(
      both(either(owner(ME), owner(OTHER)), notOwner(ME))
    );
    store.set({ include: { documentOwnerId: undefined } });
    expect(documentFilter(sharedState(store))).toEqual(notOwner(ME));
    store.set({ include: { documentOwnerId: [OTHER] } });
    expect(documentFilter(sharedState(store))).toEqual(
      both(owner(OTHER), notOwner(ME))
    );
  });

  it('repairs legacy/restored filters without changing persisted state or other tabs', () => {
    const state = queryStateFrom(
      defineQueryFilters({ include: { documentOwnerId: [ME] } })
    );
    const saved = JSON.stringify(state);
    const scoped = applyDocumentTabScope(state, 'shared', ME);
    expect(documentFilter(scoped)).toEqual(both(owner(ME), notOwner(ME)));
    expect(JSON.stringify(state)).toBe(saved);
    for (const tab of ['owned', 'attachments', 'folders', 'all', undefined]) {
      expect(applyDocumentTabScope(state, tab, ME)).toBe(state);
    }
  });

  it('retains type and tag refinements when injecting the tab constraint', () => {
    const state = queryStateFrom({
      include: {
        documentOwnerId: [ME],
        tagFilters: [
          { propertyId: 'definition', type: 'select', value: 'tag' },
        ],
      },
      exclude: {},
      documentWhere: { include: { fileType: ['pdf'] } },
    });
    const scoped = applyDocumentTabScope(state, 'shared', ME);
    expect(scoped.documentWhere).toEqual([
      { include: { fileType: ['pdf'] } },
      { exclude: { documentOwnerId: [ME] } },
    ]);
    expect(scoped.include).toEqual(state.include);
    expect(compileGraphqlFilters(scoped).propertiesFilter).toEqual(
      compileGraphqlFilters(state).propertiesFilter
    );
    expect(state.documentWhere).toHaveLength(1);
  });

  it('does not widen Shared before viewer identity is available', () => {
    const scoped = applyDocumentTabScope(
      queryStateFrom({}),
      'shared',
      undefined
    );
    expect(documentFilter(scoped)).toEqual({ literal: { id: NIL } });
  });
});
