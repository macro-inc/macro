import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { expect, it } from 'vitest';
import { assigneePropertyFilters } from './assignee-filter';
import { NO_ASSIGNEE } from './configs/base';

it('filters picked people on Assignees and picked agents on Agent, matching any of them', () => {
  expect(
    assigneePropertyFilters([
      'macro|person@example.com',
      'bot|00000000-0000-0000-0000-000000000101',
      NO_ASSIGNEE,
    ])
  ).toEqual([
    {
      propertyId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
      type: 'entity',
      value: 'macro|person@example.com',
      anyOf: 'assignee',
    },
    {
      propertyId: SYSTEM_PROPERTY_IDS.AGENT,
      type: 'entity',
      value: 'bot|00000000-0000-0000-0000-000000000101',
      anyOf: 'assignee',
    },
  ]);
});
