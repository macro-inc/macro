import { describe, expect, it } from 'vitest';
import { graphqlGroupByInput, groupByFieldOf } from './group-by-input';
import type { DatePropertyBucketing, GroupByField } from './types';

const BUCKETING: DatePropertyBucketing = {
  type: 'date_ranges',
  ranges: [
    { key: 'overdue', end: '2026-11-29T00:00:00Z' },
    { key: 'week', start: '2026-11-29T00:00:00Z', end: '2026-12-06T00:00:00Z' },
    { key: 'later', start: '2026-12-06T00:00:00Z' },
  ],
  missingValueBucketKey: 'none',
};

const CASES: [GroupByField, string][] = [
  [{ type: 'date' }, '{"field":"DATE"}'],
  [{ type: 'entity_type' }, '{"field":"ENTITY_TYPE"}'],
  [{ type: 'project' }, '{"field":"PROJECT"}'],
  [
    { type: 'property', propertyDefinitionId: 'status' },
    '{"field":"PROPERTY","propertyDefinitionId":"status"}',
  ],
  [
    { type: 'property', propertyDefinitionId: 'priority', entityType: 'TASK' },
    '{"field":"PROPERTY","propertyDefinitionId":"priority","entityType":"TASK"}',
  ],
  [
    {
      type: 'property',
      propertyDefinitionId: 'due',
      entityType: 'TASK',
      bucketing: BUCKETING,
    },
    '{"field":"PROPERTY","propertyDefinitionId":"due","entityType":"TASK",' +
      '"bucketing":{"type":"DATE_RANGES","ranges":[' +
      '{"key":"overdue","end":"2026-11-29T00:00:00Z"},' +
      '{"key":"week","start":"2026-11-29T00:00:00Z","end":"2026-12-06T00:00:00Z"},' +
      '{"key":"later","start":"2026-12-06T00:00:00Z"}],' +
      '"missingValueBucketKey":"none"}}',
  ],
];

describe('graphqlGroupByInput', () => {
  // Grouped lists key their pages on this JSON, so its keys and order are fixed.
  it.each(CASES)('sends %j as %s', (groupBy, json) => {
    expect(JSON.stringify(graphqlGroupByInput(groupBy))).toBe(json);
  });

  it.each(CASES)('reads %j back from its input', (groupBy) => {
    expect(groupByFieldOf(graphqlGroupByInput(groupBy))).toEqual(groupBy);
  });

  it('sends a grouping this build does not know as entity type', () => {
    const groupBy = { type: 'some_later_type' } as unknown as GroupByField;
    expect(JSON.stringify(graphqlGroupByInput(groupBy))).toBe(
      '{"field":"ENTITY_TYPE"}'
    );
  });

  it('groups by entity type for a field this build does not know', () => {
    const input = { field: 'SOME_LATER_FIELD' } as unknown as Parameters<
      typeof groupByFieldOf
    >[0];
    expect(groupByFieldOf(input)).toEqual({ type: 'entity_type' });
  });
});
