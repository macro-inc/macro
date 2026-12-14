import type { CrmContactEntity, TaskEntityWithProperties } from '@entity';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import type { SoupSelectedOption } from '@service-storage/generated/schemas';
import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createSortState } from '../create-sort-state';
import {
  CRM_COMPANY_SORT_OPTIONS,
  isSortOptionActive,
  SORT_CONFIGS,
  sortOptionToEntry,
} from './sort-options';

function contact(
  id: string,
  name: string,
  lastInteraction: string
): CrmContactEntity {
  return {
    type: 'crm_contact',
    id,
    name,
    ownerId: 'team-1',
    hidden: false,
    sortTs: lastInteraction,
    updatedAt: lastInteraction,
  };
}

const ROWS = [
  contact('zulu', 'zulu', '2026-01-01T00:00:00Z'),
  // Shows neither a name nor an address.
  contact('nameless', '', '2026-01-05T00:00:00Z'),
  contact('beta', 'Beta', '2026-01-01T00:00:00Z'),
  // Equal names: the newest interaction first, whichever way names run.
  contact('fox-old', 'Foxtrot', '2026-01-02T00:00:00Z'),
  contact('eclair', 'Éclair', '2026-01-01T00:00:00Z'),
  contact('fox-new', 'FOXTROT', '2026-01-03T00:00:00Z'),
  contact('alpha', 'alpha', '2026-01-01T00:00:00Z'),
];

describe('the name sort', () => {
  it('orders loaded rows as the server pages them, either way', () => {
    createRoot((dispose) => {
      const sort = createSortState(SORT_CONFIGS, ['name']);
      const order = () => {
        const compare = sort.active()[0]?.fn;
        return [...ROWS].sort(compare).map((row) => row.id);
      };

      expect(order()).toEqual([
        'alpha',
        'beta',
        'eclair',
        'fox-new',
        'fox-old',
        'zulu',
        'nameless',
      ]);

      sort.flip('name');
      expect(order()).toEqual([
        'zulu',
        'fox-new',
        'fox-old',
        'eclair',
        'beta',
        'alpha',
        'nameless',
      ]);

      dispose();
    });
  });

  it('matches and encodes A to Z and Z to A options independently', () => {
    createRoot((dispose) => {
      const sort = createSortState(SORT_CONFIGS, ['updated_at']);
      const [lastInteraction, aToZ, zToA] = CRM_COMPANY_SORT_OPTIONS;

      expect(isSortOptionActive(sort.active()[0], lastInteraction)).toBe(true);
      expect(isSortOptionActive(sort.active()[0], aToZ)).toBe(false);
      expect(isSortOptionActive(sort.active()[0], zToA)).toBe(false);

      sort.setAll([sortOptionToEntry(zToA)]);
      expect(sort.serialize()).toEqual([{ id: 'name', reversed: true }]);
      expect(isSortOptionActive(sort.active()[0], lastInteraction)).toBe(false);
      expect(isSortOptionActive(sort.active()[0], aToZ)).toBe(false);
      expect(isSortOptionActive(sort.active()[0], zToA)).toBe(true);

      sort.setAll([sortOptionToEntry(aToZ)]);
      expect(sort.serialize()).toEqual(['name']);
      expect(isSortOptionActive(sort.active()[0], aToZ)).toBe(true);
      expect(isSortOptionActive(sort.active()[0], zToA)).toBe(false);

      dispose();
    });
  });
});

describe('the status sort', () => {
  it('orders catalog options with system options by category, then catalog order', () => {
    // The categories and orders the server sends with each task's Status.
    const catalog: Record<string, SoupSelectedOption> = {
      'team-backlog': {
        id: 'team-backlog',
        group: 'backlog',
        display_order: 0,
      },
      'team-in-review': {
        id: 'team-in-review',
        group: 'started',
        display_order: 2,
      },
      'team-in-progress': {
        id: 'team-in-progress',
        group: 'started',
        display_order: 1,
      },
    };
    const task = (id: string, statusId: string): TaskEntityWithProperties => ({
      id,
      name: id,
      ownerId: 'viewer',
      type: 'document',
      fileType: 'md',
      updatedAt: null,
      subType: { type: 'task' },
      properties: [
        {
          id: `${id}-status`,
          definition: {
            id: SYSTEM_PROPERTY_IDS.STATUS,
            display_name: 'Status',
            data_type: 'SELECT_STRING',
            is_multi_select: false,
            specific_entity_type: null,
            is_metadata: false,
            is_system: true,
            owner: { scope: 'system' },
            created_at: '2026-01-01T00:00:00Z',
            updated_at: '2026-01-01T00:00:00Z',
          },
          value: { type: 'SelectOption', value: [statusId] },
          selected_options: catalog[statusId] ? [catalog[statusId]] : undefined,
        },
      ],
    });
    const tasks = [
      task('canceled', PROPERTY_OPTION_IDS.STATUS.CANCELED),
      task('unknown', 'not-a-status'),
      task('team-in-review', 'team-in-review'),
      task('not-started', PROPERTY_OPTION_IDS.STATUS.NOT_STARTED),
      task('team-in-progress', 'team-in-progress'),
      task('completed', PROPERTY_OPTION_IDS.STATUS.COMPLETED),
      task('team-backlog', 'team-backlog'),
    ];

    expect(
      tasks.sort(SORT_CONFIGS.status.fn).map((entity) => entity.id)
    ).toEqual([
      'team-backlog',
      'not-started',
      'team-in-progress',
      'team-in-review',
      'completed',
      'canceled',
      'unknown',
    ]);
  });
});
