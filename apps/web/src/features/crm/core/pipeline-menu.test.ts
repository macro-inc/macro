import { describe, expect, it } from 'vitest';
import type { Pipeline } from './pipeline';
import { pipelineMenuItems } from './pipeline-menu';

const pipeline = (grant: Pipeline['grant']): Pipeline => ({
  id: 'pipeline',
  teamId: 'team',
  name: 'Deals',
  userId: 'macro|owner@example.com',
  recordType: 'company',
  databaseId: 'database',
  tableId: 'table',
  primaryColumnId: 'company',
  sharing: 'team',
  grant,
  createdAt: '2026-12-01T00:00:00Z',
  trashedAt: null,
});

const desktop = { splits: true, tabs: false };

describe('pipelineMenuItems', () => {
  it('offers the owner every action, trash last', () => {
    expect(pipelineMenuItems(pipeline('owner'), desktop)).toEqual([
      ['open-in-split'],
      ['rename'],
      ['copy-link', 'share'],
      ['trash'],
    ]);
  });

  it('lets an editor rename but never trash', () => {
    expect(pipelineMenuItems(pipeline('edit'), desktop)).toEqual([
      ['open-in-split'],
      ['rename'],
      ['copy-link', 'share'],
    ]);
  });

  it('leaves a viewer or commenter only opening, the link and sharing', () => {
    for (const grant of ['view', 'comment'] as const) {
      expect(pipelineMenuItems(pipeline(grant), desktop)).toEqual([
        ['open-in-split'],
        ['copy-link', 'share'],
      ]);
    }
  });

  it('opens in a new tab only where the app has tabs, and in a split only where there are splits', () => {
    expect(
      pipelineMenuItems(pipeline('view'), { splits: true, tabs: true })[0]
    ).toEqual(['open-in-split', 'open-in-tab']);
    expect(
      pipelineMenuItems(pipeline('view'), { splits: false, tabs: false })
    ).toEqual([['copy-link', 'share']]);
  });
});
