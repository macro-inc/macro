// @vitest-environment node
import { notifyEntityPropertyEntityChanged } from '@queries/soup/graphql/entity-property-revalidation';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DatabaseViewColumn } from '../../database/core/database-view';
import type { DatabaseRow } from '../../database/core/table';
import {
  useEntityPropertySync,
  visibleReferencedEntityKeys,
} from './entity-property-sync';

const disposers: (() => void)[] = [];
afterEach(() => {
  disposers.splice(0).forEach((dispose) => dispose());
  vi.useRealTimers();
});

const specDocColumn: DatabaseViewColumn = {
  id: 'spec-doc',
  name: 'Spec Doc',
  dataType: 'ENTITY',
  specificEntityType: 'DOCUMENT',
  isMultiSelect: false,
  options: [],
  writable: true,
};

const specRoleColumn: DatabaseViewColumn = {
  id: 'spec-role',
  name: 'Spec Role',
  dataType: 'SELECT_STRING',
  isMultiSelect: false,
  options: [],
  writable: false,
  entityProperty: {
    sourceColumnId: 'spec-doc',
    targetPropertyId: 'role-def',
    targetStatus: 'available',
  },
};

const rows: DatabaseRow[] = [
  { rowId: 'r1', cells: { 'spec-doc': 'doc-1' } },
  { rowId: 'r2', cells: { 'spec-doc': 'doc-2' } },
  { rowId: 'r3', cells: { 'spec-doc': null } },
];

describe('visibleReferencedEntityKeys', () => {
  it('returns empty when no entity-property columns exist on the table', () => {
    expect(visibleReferencedEntityKeys([specDocColumn], rows).size).toBe(0);
  });

  it('collects normalized keys only for source columns referenced by entity-property columns', () => {
    const unusedProjectColumn: DatabaseViewColumn = {
      id: 'proj',
      name: 'Project',
      dataType: 'ENTITY',
      specificEntityType: 'INITIATIVE',
      isMultiSelect: false,
      options: [],
      writable: true,
    };
    const keys = visibleReferencedEntityKeys(
      [specDocColumn, unusedProjectColumn, specRoleColumn],
      [
        { rowId: 'r1', cells: { 'spec-doc': 'doc-1', proj: 'init-1' } },
        { rowId: 'r2', cells: { 'spec-doc': 'doc-2', proj: 'init-2' } },
      ]
    );
    expect([...keys].sort()).toEqual([
      'GraphqlSoupDocument:doc-1',
      'GraphqlSoupDocument:doc-2',
    ]);
  });
});

describe('useEntityPropertySync', () => {
  it('debounces refreshes and triggers only for visible referenced entities', () => {
    vi.useFakeTimers();
    const onRefresh = vi.fn();
    const [columns, setColumns] = createSignal<DatabaseViewColumn[]>([
      specDocColumn,
      specRoleColumn,
    ]);
    const [visibleRows] = createSignal<DatabaseRow[]>(rows);

    createRoot((dispose) => {
      disposers.push(dispose);
      useEntityPropertySync({
        columns,
        rows: visibleRows,
        onRefresh,
        debounceMs: 250,
      });
    });

    // Unrelated document change does not trigger a refresh.
    notifyEntityPropertyEntityChanged('DOCUMENT', 'doc-unrelated');
    vi.advanceTimersByTime(300);
    expect(onRefresh).not.toHaveBeenCalled();

    // Multiple rapid changes to referenced entities coalesce into one refresh.
    notifyEntityPropertyEntityChanged('DOCUMENT', 'doc-1');
    notifyEntityPropertyEntityChanged('TASK', 'doc-2');
    vi.advanceTimersByTime(249);
    expect(onRefresh).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(onRefresh).toHaveBeenCalledTimes(1);

    // Removing the last entity-property column unsubscribes the listener.
    setColumns([specDocColumn]);
    notifyEntityPropertyEntityChanged('DOCUMENT', 'doc-1');
    vi.advanceTimersByTime(300);
    expect(onRefresh).toHaveBeenCalledTimes(1);
  });
});
