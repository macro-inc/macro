import { describe, expect, it } from 'vitest';
import {
  canAddPipelineEntries,
  type Pipeline,
  pipelinesMatching,
} from './pipeline';

const pipeline = (overrides: Partial<Pipeline>): Pipeline => ({
  id: 'pipeline',
  teamId: 'team',
  name: 'Deals',
  userId: 'macro|owner@example.com',
  recordType: 'company',
  databaseId: 'database',
  tableId: 'table',
  primaryColumnId: 'company',
  sharing: 'team',
  grant: 'edit',
  createdAt: '2026-12-01T00:00:00Z',
  trashedAt: null,
  ...overrides,
});

describe('canAddPipelineEntries', () => {
  it('keeps an editor whose CRM access is denied from starting a tracked entry', () => {
    expect(
      canAddPipelineEntries(pipeline({ recordType: 'company' }), false)
    ).toBe(false);
    expect(
      canAddPipelineEntries(pipeline({ recordType: 'contact' }), false)
    ).toBe(false);
  });

  it('lets that editor add to a pipeline of free-form rows', () => {
    expect(canAddPipelineEntries(pipeline({ recordType: null }), false)).toBe(
      true
    );
  });

  it('lets an editor with CRM access add, and never a viewer', () => {
    expect(canAddPipelineEntries(pipeline({ grant: 'owner' }), true)).toBe(
      true
    );
    expect(canAddPipelineEntries(pipeline({ grant: 'edit' }), true)).toBe(true);
    expect(canAddPipelineEntries(pipeline({ grant: 'comment' }), true)).toBe(
      false
    );
    expect(
      canAddPipelineEntries(pipeline({ grant: 'view', recordType: null }), true)
    ).toBe(false);
  });
});

describe('pipelinesMatching', () => {
  it('finds pipelines by any part of the name, ignoring case and trashed ones', () => {
    const pipelines = [
      pipeline({ id: 'deals', name: 'Enterprise Deals' }),
      pipeline({ id: 'hiring', name: 'Hiring' }),
      pipeline({
        id: 'old',
        name: 'Old deals',
        trashedAt: '2026-12-02T00:00:00Z',
      }),
    ];

    expect(pipelinesMatching(pipelines, ' DEAL').map(({ id }) => id)).toEqual([
      'deals',
    ]);
    expect(pipelinesMatching(pipelines, '').map(({ id }) => id)).toEqual([
      'deals',
      'hiring',
    ]);
  });
});
