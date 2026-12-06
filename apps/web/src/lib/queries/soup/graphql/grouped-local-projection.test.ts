import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { describe, expect, it } from 'vitest';
import { parseCacheRevision } from '../../../graphql-cache/protocol';
import type {
  GroupedSoupInitialInput,
  GroupSoupQuery,
  SoupItemFieldsFragment,
} from '../../../service-clients/service-storage/graphql/generated/graphql';
import { resolveGroupMetaForKey } from '../grouped/api';
import {
  localSoupGroupKeys,
  mergeGroupedSoupBins,
  projectLocalGroupedSoup,
} from './grouped-local-projection';
import { groupedDocument } from './grouped-test-fixtures';
import { soupItemKey } from './reconciliation';

const input: GroupedSoupInitialInput = {
  groupBy: { field: 'PROPERTY', propertyDefinitionId: 'status-definition' },
  sortMethod: 'UPDATED_AT',
};
const now = new Date('2026-10-10T12:00:00Z');

function snapshot(
  records: SoupItemFieldsFragment[],
  retainedKeys: string[] = []
) {
  return {
    revision: parseCacheRevision('1'),
    optimistic: false,
    keys: [...records.map(soupItemKey), ...retainedKeys],
    retainedKeys,
    records: records.map((record) => ({
      recordKey: soupItemKey(record),
      record,
    })),
  };
}

describe('loaded grouped pages', () => {
  it('merges overlapping pages without rescanning earlier item identities', () => {
    let identityReads = 0;
    const items = Array.from({ length: 200 }, (_, index) => ({
      ...groupedDocument(String(index)),
      get id() {
        identityReads += 1;
        return String(index);
      },
    }));
    const pages: GroupSoupQuery[] = Array.from({ length: 20 }, (_, index) => ({
      user: {
        id: 'viewer',
        groupSoup: {
          bins: [
            {
              key: 'todo',
              displayOrder: null,
              label: null,
              totalCount: 300 - index * 10,
              nextCursor: `page-${index + 1}`,
              items: items.slice(index * 10, index * 10 + 10),
            },
          ],
        },
      },
    }));
    pages.push({
      user: {
        id: 'viewer',
        groupSoup: {
          bins: [
            {
              key: 'todo',
              displayOrder: null,
              label: null,
              totalCount: 0,
              nextCursor: null,
              items: [groupedDocument('0', ['done'])],
            },
          ],
        },
      },
    });
    const merged = mergeGroupedSoupBins(pages);
    expect(identityReads).toBeLessThanOrEqual(items.length * 2);
    expect(merged).toHaveLength(1);
    expect(merged[0].items).toHaveLength(200);
    expect(merged[0].items[0]).toBe(items[0]);
    expect(merged[0].items[199]).toBe(items[199]);
    expect(merged[0].totalCount).toBe(300);
    expect(merged[0].nextCursor).toBe('page-1');
    expect(pages[0].user.groupSoup.bins[0].items).toHaveLength(10);
  });
});

describe('local grouped Soup projection', () => {
  it('moves loaded date values between half-open ranges while preserving unloaded counts', () => {
    const dateInput: GroupedSoupInitialInput = {
      groupBy: {
        field: 'PROPERTY',
        propertyDefinitionId: 'review-date',
        bucketing: {
          type: 'DATE_RANGES',
          ranges: [
            { key: 'review_soon', start: null, end: '2026-11-01T00:00:00Z' },
            { key: 'review_later', start: '2026-11-01T00:00:00Z', end: null },
          ],
          missingValueBucketKey: 'no_review_date',
        },
      },
      sortMethod: 'UPDATED_AT',
    };
    const a = groupedDocument('a');
    a.properties[0] = {
      ...a.properties[0],
      propertyDefinitionId: 'review-date',
      dataType: 'DATE',
      isMultiSelect: false,
      value: {
        __typename: 'GraphqlDatePropertyValue',
        dateValue: '2026-10-31T23:59:59Z',
        dateHasTime: false,
      },
    };
    const b = { ...a, id: 'b' };
    const moved = {
      ...a,
      properties: [
        {
          ...a.properties[0],
          value: {
            __typename: 'GraphqlDatePropertyValue' as const,
            dateValue: '2026-11-01T00:00:00Z',
            dateHasTime: false,
          },
        },
      ],
    };
    expect(localSoupGroupKeys(a, dateInput, now)).toEqual(['review_soon']);
    expect(localSoupGroupKeys(moved, dateInput, now)).toEqual(['review_later']);
    expect(
      localSoupGroupKeys({ ...a, properties: [] }, dateInput, now)
    ).toEqual(['no_review_date']);
    expect(
      projectLocalGroupedSoup(
        [
          {
            key: 'review_soon',
            items: [a, b],
            displayOrder: null,
            label: null,
            totalCount: 30,
            nextCursor: 'more',
          },
          {
            key: 'review_later',
            items: [],
            displayOrder: null,
            label: null,
            totalCount: 4,
            nextCursor: 'later',
          },
        ],
        new Map(),
        snapshot([moved, b]),
        dateInput,
        now
      )
    ).toEqual([
      {
        key: 'review_soon',
        items: [b],
        displayOrder: null,
        label: null,
        totalCount: 29,
        nextCursor: 'more',
      },
      {
        key: 'review_later',
        items: [moved],
        displayOrder: null,
        label: null,
        totalCount: 5,
        nextCursor: 'later',
      },
    ]);
  });

  it('bins a whole day by its midnight in the zone the input sent, a timed date by its instant', () => {
    // Los Angeles boundaries: the viewer's November starts at 07:00 UTC.
    const dateInput: GroupedSoupInitialInput = {
      groupBy: {
        field: 'PROPERTY',
        propertyDefinitionId: 'review-date',
        bucketing: {
          type: 'DATE_RANGES',
          ranges: [
            { key: 'october', start: null, end: '2026-11-01T07:00:00Z' },
            { key: 'november', start: '2026-11-01T07:00:00Z', end: null },
          ],
          missingValueBucketKey: 'no_review_date',
        },
      },
      sortMethod: 'UPDATED_AT',
    };
    const dated = (dateHasTime: boolean) => {
      const item = groupedDocument('a');
      item.properties[0] = {
        ...item.properties[0],
        propertyDefinitionId: 'review-date',
        dataType: 'DATE',
        isMultiSelect: false,
        value: {
          __typename: 'GraphqlDatePropertyValue',
          dateValue: '2026-11-01T00:00:00Z',
          dateHasTime,
        },
      };
      return item;
    };
    const zoned = { ...dateInput, timeZone: 'America/Los_Angeles' };

    expect(localSoupGroupKeys(dated(false), dateInput, now)).toEqual([
      'october',
    ]);
    expect(localSoupGroupKeys(dated(false), zoned, now)).toEqual(['november']);
    expect(localSoupGroupKeys(dated(true), zoned, now)).toEqual(['october']);
  });

  it('retains server membership for an unfamiliar grouping while refreshing rows', () => {
    const before = groupedDocument('a');
    const next = { ...groupedDocument('a', ['done']), displayName: 'Updated' };
    const fromNewerServer = JSON.parse('"ASSIGNEE"');

    expect(
      projectLocalGroupedSoup(
        [
          {
            key: 'server-group',
            label: null,
            items: [before],
            displayOrder: null,
            totalCount: 30,
            nextCursor: 'more',
          },
        ],
        new Map(),
        snapshot([next]),
        { ...input, groupBy: { field: fromNewerServer } },
        now
      )
    ).toEqual([
      {
        key: 'server-group',
        label: null,
        items: [next],
        displayOrder: null,
        totalCount: 30,
        nextCursor: 'more',
      },
    ]);
  });

  it('moves normalized rows and removes filter nonmatches without losing unknown rows', () => {
    const a = groupedDocument('a');
    const b = groupedDocument('b');
    const unknown = groupedDocument('unknown');
    const baseline = [
      {
        key: 'todo',
        label: null,
        items: [a, b, unknown],
        displayOrder: null,
        totalCount: 30,
        nextCursor: 'more',
      },
    ];
    const next = groupedDocument('a', ['done']);
    const result = projectLocalGroupedSoup(
      baseline,
      new Map(),
      snapshot([next], [soupItemKey(unknown)]),
      input,
      now
    );
    expect(result).toEqual([
      {
        key: 'todo',
        items: [unknown],
        displayOrder: null,
        label: null,
        totalCount: 28,
        nextCursor: 'more',
      },
      {
        key: 'done',
        items: [next],
        displayOrder: null,
        label: null,
        totalCount: 1,
        nextCursor: null,
      },
    ]);
    expect(result[1].items[0]).toBe(next);
    expect(baseline[0].items).toEqual([a, b, unknown]);
  });

  it('prefers selected then current display fields without changing baseline membership', () => {
    const selectedBefore = groupedDocument('selected');
    const retained = groupedDocument('retained');
    const missing = groupedDocument('missing');
    const excluded = groupedDocument('excluded');
    const selected = { ...selectedBefore, displayName: 'Selected name' };
    const current = {
      ...groupedDocument('retained', ['done']),
      displayName: 'Current name',
    };
    const currentItems = new Map([
      [
        soupItemKey(selectedBefore),
        { ...selectedBefore, displayName: 'Older name' },
      ],
      [soupItemKey(retained), current],
      [soupItemKey(excluded), excluded],
    ]);
    expect(
      projectLocalGroupedSoup(
        [
          {
            key: 'todo',
            label: null,
            items: [selectedBefore, retained, missing, excluded],
            displayOrder: null,
            totalCount: 30,
            nextCursor: 'more',
          },
        ],
        currentItems,
        snapshot([selected], [soupItemKey(retained), soupItemKey(missing)]),
        input,
        now
      )
    ).toEqual([
      {
        key: 'todo',
        label: null,
        items: [selected, current, missing],
        displayOrder: null,
        totalCount: 29,
        nextCursor: 'more',
      },
    ]);
  });

  it('uses complete old multi-value membership rather than just loaded bins for count deltas', () => {
    const before = groupedDocument('a', ['todo', 'done']);
    const after = groupedDocument('a', ['done']);
    expect(
      projectLocalGroupedSoup(
        [
          {
            key: 'todo',
            label: null,
            items: [before],
            displayOrder: null,
            totalCount: 30,
            nextCursor: 'todo-more',
          },
          {
            key: 'done',
            items: [],
            displayOrder: null,
            label: null,
            totalCount: 20,
            nextCursor: 'done-more',
          },
        ],
        new Map(),
        snapshot([after]),
        input,
        now
      )
    ).toEqual([
      {
        key: 'todo',
        items: [],
        displayOrder: null,
        label: null,
        totalCount: 29,
        nextCursor: 'todo-more',
      },
      {
        key: 'done',
        items: [after],
        displayOrder: null,
        label: null,
        totalCount: 20,
        nextCursor: 'done-more',
      },
    ]);
  });

  it('ignores bounded flat candidates outside the baseline', () => {
    expect(
      projectLocalGroupedSoup(
        [],
        new Map(),
        snapshot([groupedDocument('new')]),
        input,
        now
      )
    ).toEqual([]);
  });

  it('shows a candidate a write linked into the cached pages, counted once', () => {
    const a = groupedDocument('a');
    const created = groupedDocument('created');
    const baseline = [
      {
        key: 'todo',
        label: null,
        items: [a],
        displayOrder: null,
        totalCount: 5,
        nextCursor: 'more',
      },
    ];
    const result = projectLocalGroupedSoup(
      baseline,
      new Map([[soupItemKey(created), created]]),
      snapshot([created, a]),
      input,
      now
    );
    expect(result).toEqual([
      {
        key: 'todo',
        items: [created, a],
        displayOrder: null,
        label: null,
        totalCount: 6,
        nextCursor: 'more',
      },
    ]);
    // Without server projection facts the cache does not select it yet.
    expect(
      projectLocalGroupedSoup(
        baseline,
        new Map([[soupItemKey(created), created]]),
        snapshot([a]),
        input,
        now
      )[0]
    ).toMatchObject({ items: [created, a], totalCount: 6 });
    // A candidate no write linked stays out.
    expect(
      projectLocalGroupedSoup(
        baseline,
        new Map(),
        snapshot([created, a]),
        input,
        now
      )[0]
    ).toMatchObject({ items: [a], totalCount: 5 });
  });

  it('moves date buckets at midnight using the actual previous bin, not a recomputed old bucket', () => {
    const row = { ...groupedDocument('a'), updatedAt: '2026-10-09T23:30:00Z' };
    expect(
      projectLocalGroupedSoup(
        [
          {
            key: 'today',
            items: [row],
            displayOrder: null,
            label: null,
            totalCount: 8,
            nextCursor: 'more',
          },
        ],
        new Map(),
        snapshot([row]),
        { ...input, groupBy: { field: 'DATE' } },
        now
      )
    ).toEqual([
      {
        key: 'today',
        items: [],
        displayOrder: null,
        label: null,
        totalCount: 7,
        nextCursor: 'more',
      },
      {
        key: 'yesterday',
        items: [row],
        displayOrder: null,
        label: null,
        totalCount: 1,
        nextCursor: null,
      },
    ]);
  });

  it.each([
    ['2026-10-11T00:00:00Z', 'this_week'],
    ['2026-10-10T00:00:00Z', 'today'],
    ['2026-10-09T00:00:00Z', 'yesterday'],
    ['2026-10-04T00:00:00Z', 'this_week'],
    ['2026-10-03T00:00:00Z', 'last_week'],
    ['2026-09-27T00:00:00Z', 'last_week'],
    ['2026-09-26T00:00:00Z', 'this_month'],
    ['2026-09-10T00:00:00Z', 'this_month'],
    ['2026-09-09T00:00:00Z', 'last_month'],
    ['2026-08-11T00:00:00Z', 'last_month'],
    ['2026-08-10T00:00:00Z', 'older'],
  ])('matches grouped SQL date boundaries for %s', (updatedAt, key) => {
    expect(
      localSoupGroupKeys(
        { ...groupedDocument('a'), updatedAt },
        { ...input, groupBy: { field: 'DATE' } },
        now
      )
    ).toEqual([key]);
  });

  it('matches canonical property entity scopes and preserves unsupported viewed-date grouping', () => {
    expect(
      localSoupGroupKeys(
        groupedDocument('a'),
        { ...input, groupBy: { ...input.groupBy, entityType: 'TASK' } },
        now
      )
    ).toEqual(['todo']);
    expect(
      localSoupGroupKeys(
        groupedDocument('a'),
        { ...input, groupBy: { ...input.groupBy, entityType: 'DOCUMENT' } },
        now
      )
    ).toEqual(['']);
    expect(
      localSoupGroupKeys(
        groupedDocument('a'),
        { groupBy: { field: 'DATE' }, sortMethod: 'VIEWED_UPDATED' },
        now
      )
    ).toBeUndefined();
  });

  it('moves project groups with the initiative property despite a different folder', () => {
    const task = groupedDocument('a');
    task.projectId = 'legacy-folder';
    task.properties[0] = {
      ...task.properties[0],
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
      value: {
        __typename: 'GraphqlEntityReferencePropertyValue',
        references: [
          {
            entityId: 'initiative-1',
            entityType: 'INITIATIVE',
            specificMessageId: null,
          },
        ],
      },
    };
    const projectInput: GroupedSoupInitialInput = {
      groupBy: { field: 'PROJECT' },
    };
    expect(localSoupGroupKeys(task, projectInput, now)).toEqual([
      'initiative-1',
    ]);
    expect(resolveGroupMetaForKey({ type: 'project' }, '')?.label).toBe(
      'No Project'
    );

    const unassigned = { ...task, properties: [] };
    const result = projectLocalGroupedSoup(
      [
        {
          key: 'initiative-1',
          items: [task],
          label: 'Project One',
          displayOrder: null,
          totalCount: 1,
          nextCursor: null,
        },
      ],
      new Map(),
      snapshot([unassigned]),
      projectInput,
      now
    );
    expect(
      result.find((bin) => bin.key === '')?.items.map((item) => item.id)
    ).toEqual(['a']);
    expect(result.find((bin) => bin.key === 'initiative-1')?.totalCount).toBe(
      0
    );
    // The server's name stays with its group; a group created locally has
    // none until the next grouped page labels it.
    expect(result.find((bin) => bin.key === 'initiative-1')?.label).toBe(
      'Project One'
    );
    expect(result.find((bin) => bin.key === '')?.label).toBeNull();
  });

  it('distinguishes known empty property values from unknown grouping evidence', () => {
    expect(localSoupGroupKeys(groupedDocument('a', []), input, now)).toEqual([
      '',
    ]);
    expect(
      localSoupGroupKeys(
        { ...groupedDocument('a'), projectId: 'project-2' },
        { ...input, groupBy: { field: 'PROJECT' } },
        now
      )
    ).toEqual(['']);
    const linked = groupedDocument('a');
    linked.properties[0].value = {
      __typename: 'GraphqlLinkPropertyValue',
      urls: ['https://example.com', 'https://example.com'],
    };
    expect(localSoupGroupKeys(linked, input, now)).toEqual([
      'https://example.com',
    ]);
    linked.properties[0].value = {
      __typename: 'GraphqlNumberPropertyValue',
      numberValue: 3,
    };
    expect(localSoupGroupKeys(linked, input, now)).toEqual(['']);
  });
});
