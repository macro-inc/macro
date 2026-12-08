import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { describe, expect, it } from 'vitest';
import {
  type LocalSoupSort,
  materializeReconciledSoup,
  propertySortPrimary,
  soupItemKey,
  soupPropertySortBaseline,
  soupReconciliationBaseline,
  unreconciledServerRecords,
  utcOffsetMinutes,
} from './reconciliation';

const item = (id: string, typename = 'GraphqlSoupDocument') =>
  ({
    __typename: typename,
    id,
    documentName: id,
    createdAt: '2026-01-01T00:00:00.123456Z',
    updatedAt: '2026-02-01T00:00:00.654321Z',
  }) as GraphqlSoupItem;

describe('flat Soup baseline reconciliation', () => {
  it('uses normalized identities across entity kinds and preserves timestamp precision', () => {
    const document = item('same');
    const project = item('same', 'GraphqlSoupProject');
    const chat = item('same', 'GraphqlSoupChat');
    expect(
      soupReconciliationBaseline(
        [document, project, chat, document],
        'UPDATED_AT'
      )
    ).toEqual(
      [document, project, chat].map((record) => ({
        key: soupItemKey(record),
        sortTimestamp: '2026-02-01T00:00:00.654321Z',
      }))
    );
    expect(
      soupReconciliationBaseline([document], 'CREATED_AT')?.[0].sortTimestamp
    ).toBe('2026-01-01T00:00:00.123456Z');
  });

  it('uses the start of an active call and the end of an archived call for update order', () => {
    const active = {
      __typename: 'GraphqlSoupCall',
      id: 'active-call',
      startedAt: '2026-01-01T00:00:00.123456Z',
      endedAt: null,
    };
    const archived = {
      ...active,
      id: 'archived-call',
      endedAt: '2026-02-01T00:00:00.654321Z',
    };
    const partial = {
      __typename: 'GraphqlSoupCall',
      id: 'partial-call',
      startedAt: active.startedAt,
    };

    expect(
      soupReconciliationBaseline([active, archived], 'UPDATED_AT')
    ).toEqual([
      { key: 'GraphqlSoupCall:active-call', sortTimestamp: active.startedAt },
      { key: 'GraphqlSoupCall:archived-call', sortTimestamp: archived.endedAt },
    ]);
    expect(soupReconciliationBaseline([archived], 'CREATED_AT')).toEqual([
      {
        key: 'GraphqlSoupCall:archived-call',
        sortTimestamp: archived.startedAt,
      },
    ]);
    expect(soupReconciliationBaseline([partial], 'UPDATED_AT')).toBeUndefined();
  });

  it('refuses missing sort evidence and oversized baselines rather than dropping server rows', () => {
    expect(
      soupReconciliationBaseline(
        [{ ...item('a'), updatedAt: undefined } as unknown as GraphqlSoupItem],
        'UPDATED_AT'
      )
    ).toBeUndefined();
    expect(
      soupReconciliationBaseline(
        Array.from({ length: 5001 }, (_, i) => item(String(i))),
        'UPDATED_AT'
      )
    ).toBeUndefined();
  });

  it('merges new server rows without duplicates or resurrecting covered removals', () => {
    const kept = item('kept');
    const removed = item('removed');
    const candidate = item('candidate');
    const nextPage = item('next-page');
    const sameIdProject = item('candidate', 'GraphqlSoupProject');
    const baselineKeys = new Set([soupItemKey(kept), soupItemKey(removed)]);
    const displayedKeys = new Set([soupItemKey(kept), soupItemKey(candidate)]);
    expect(
      unreconciledServerRecords(
        [kept, removed, candidate, nextPage, nextPage, sameIdProject],
        baselineKeys,
        displayedKeys
      )
    ).toEqual([nextPage, sameIdProject]);
    expect(baselineKeys.size).toBe(2);
    expect(displayedKeys.size).toBe(2);
  });

  it('retains unknown baseline display data, omits unrenderable new items and never resurrects removals', () => {
    const kept = item('kept');
    const removed = item('removed');
    const newItem = item('new');
    const selected = [{ recordKey: soupItemKey(newItem), record: newItem }];
    expect(
      materializeReconciledSoup(
        [
          soupItemKey(newItem),
          soupItemKey(kept),
          'GraphqlSoupDocument:unrenderable',
          soupItemKey(kept),
        ],
        selected,
        [kept, removed]
      )
    ).toEqual({ records: [newItem, kept], droppedDuplicates: false });
  });

  it('keeps the first contact of each email, as the server lists one per email', () => {
    const contact = (id: string, contactEmail: string | null) =>
      ({
        __typename: 'GraphqlSoupCrmContact',
        id,
        contactEmail,
      }) as unknown as GraphqlSoupItem;
    const latest = contact('latest', 'Ada@Example.com ');
    const shadowed = contact('shadowed', ' ada@example.com');
    const unnamed = contact('unnamed', null);
    const alsoUnnamed = contact('also-unnamed', null);
    const other = contact('other', 'grace@example.com');
    expect(
      materializeReconciledSoup(
        [latest, shadowed, unnamed, alsoUnnamed, other].map(soupItemKey),
        [latest, shadowed, unnamed, alsoUnnamed, other].map((record) => ({
          recordKey: soupItemKey(record),
          record,
        })),
        []
      )
    ).toEqual({
      records: [latest, unnamed, alsoUnnamed, other],
      droppedDuplicates: true,
    });
  });
});

describe('CRM sort evidence', () => {
  const company = (viewedAt: string | null) =>
    ({
      __typename: 'GraphqlSoupCrmCompany',
      id: 'company',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-02-01T00:00:00Z',
      viewedAt,
    }) as unknown as GraphqlSoupItem;
  const contact = {
    __typename: 'GraphqlSoupCrmContact',
    id: 'contact',
    firstInteraction: '2026-01-05T00:00:00Z',
    lastInteraction: '2026-02-05T00:00:00Z',
    createdAt: '2026-03-01T00:00:00Z',
    updatedAt: '2026-03-02T00:00:00Z',
    viewedAt: null,
  } as unknown as GraphqlSoupItem;
  const timestamp = (record: GraphqlSoupItem, sort: LocalSoupSort) =>
    soupReconciliationBaseline([record], sort)?.[0]?.sortTimestamp;

  it('orders by the view, else the update key the server falls back to', () => {
    expect(timestamp(company('2026-03-01T00:00:00Z'), 'VIEWED_UPDATED')).toBe(
      '2026-03-01T00:00:00Z'
    );
    expect(timestamp(company(null), 'VIEWED_UPDATED')).toBe(
      '2026-02-01T00:00:00Z'
    );
    expect(timestamp(contact, 'VIEWED_UPDATED')).toBe('2026-02-05T00:00:00Z');
  });

  it('orders contacts by interaction, not lifecycle times', () => {
    expect(timestamp(contact, 'CREATED_AT')).toBe('2026-01-05T00:00:00Z');
    expect(timestamp(contact, 'UPDATED_AT')).toBe('2026-02-05T00:00:00Z');
  });

  it('has no view evidence for other records or unselected views', () => {
    expect(timestamp(item('doc'), 'VIEWED_UPDATED')).toBeUndefined();
    const { viewedAt: _, ...unselected } = company(null) as unknown as Record<
      string,
      unknown
    >;
    expect(
      timestamp(unselected as unknown as GraphqlSoupItem, 'VIEWED_UPDATED')
    ).toBeUndefined();
  });
});

describe('property sort evidence', () => {
  const due = '00000000-0000-4000-8000-0000000000d1';
  const status = '00000000-0000-4000-8000-0000000000e1';
  const date = (dateValue: string, dateHasTime: boolean) => ({
    __typename: 'GraphqlSoupDocument',
    id: dateValue,
    updatedAt: '2026-01-02T00:00:00Z',
    properties: [
      {
        propertyDefinitionId: due,
        value: {
          __typename: 'GraphqlDatePropertyValue',
          dateValue,
          dateHasTime,
        },
      },
    ],
  });
  const dateSort = {
    kind: 'date',
    definitionId: due,
    offsetMinutes: -300,
  } as const;
  const minutes = (iso: string) => Date.parse(iso) / 60_000;

  it('reads a whole day at midnight in the offset and a timed value as is', () => {
    expect(
      propertySortPrimary(date('2026-01-05T00:00:00Z', false), dateSort)
    ).toBe(minutes('2026-01-05T00:00:00Z') + 300);
    expect(
      propertySortPrimary(date('2026-01-05T00:00:00Z', true), dateSort)
    ).toBe(minutes('2026-01-05T00:00:00Z'));
    // Not at UTC midnight: an instant, whatever `hasTime` says.
    expect(
      propertySortPrimary(date('2026-01-05T10:30:59.999Z', false), dateSort)
    ).toBe(minutes('2026-01-05T10:30:00Z'));
    // Before 1970 the minute rounds down, as the cache's does.
    expect(
      propertySortPrimary(date('1969-12-31T23:59:30Z', true), dateSort)
    ).toBe(-1);
  });

  it('takes the lowest ranked option and ignores options without a rank', () => {
    const record = {
      __typename: 'GraphqlSoupDocument',
      id: 'task',
      properties: [
        {
          propertyDefinitionId: status,
          value: {
            __typename: 'GraphqlSelectOptionPropertyValue',
            optionIds: ['a', 'b', 'gone'],
          },
        },
      ],
    };
    const sort = (ranks: Array<{ optionId: string; rank: number }>) =>
      ({ kind: 'option', definitionId: status, ranks }) as const;
    expect(
      propertySortPrimary(
        record,
        sort([
          { optionId: 'a', rank: 3 },
          { optionId: 'b', rank: 1 },
        ])
      )
    ).toBe(1);
    expect(propertySortPrimary(record, sort([]))).toBeUndefined();
  });

  const undated = {
    __typename: 'GraphqlSoupDocument',
    id: 'undated',
    updatedAt: '2026-01-03T00:00:00Z',
  };

  it('gives each row its update time and a key only when it has one', () => {
    expect(
      soupPropertySortBaseline(
        [date('2026-01-05T00:00:00Z', true), undated],
        dateSort
      )
    ).toEqual([
      {
        key: 'GraphqlSoupDocument:2026-01-05T00:00:00Z',
        sortTimestamp: '2026-01-02T00:00:00Z',
        sortPrimary: minutes('2026-01-05T00:00:00Z'),
      },
      {
        key: 'GraphqlSoupDocument:undated',
        sortTimestamp: '2026-01-03T00:00:00Z',
      },
    ]);
    // No update time is no evidence.
    expect(
      soupPropertySortBaseline(
        [{ __typename: 'GraphqlSoupDocument', id: 'x' }],
        dateSort
      )
    ).toBeUndefined();
  });

  it('reads a zone offset at a moment, east positive', () => {
    const winter = new Date('2026-01-15T12:00:00Z');
    const summer = new Date('2026-07-15T12:00:00Z');
    expect(utcOffsetMinutes(undefined, winter)).toBe(0);
    expect(utcOffsetMinutes('America/New_York', winter)).toBe(-300);
    expect(utcOffsetMinutes('America/New_York', summer)).toBe(-240);
    expect(utcOffsetMinutes('Asia/Kolkata', winter)).toBe(330);
    expect(utcOffsetMinutes('UTC', winter)).toBe(0);
    expect(utcOffsetMinutes('Not/AZone', winter)).toBeUndefined();
  });
});
