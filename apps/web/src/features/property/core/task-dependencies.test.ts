import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { describe, expect, it } from 'vitest';
import { statusOf } from './task-dependencies';

describe('statusOf', () => {
  it("keeps a blocker's Status color from the dependency read", () => {
    expect(
      statusOf([
        {
          propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
          value: {
            __typename: 'GraphqlSelectOptionPropertyValue',
            optionIds: ['team-doing'],
            selectedOptions: [
              {
                id: 'team-doing',
                group: 'started',
                sourceOptionId: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
                displayOrder: 1,
                color: '#E5484D',
              },
            ],
          },
        },
      ])
    ).toEqual({
      id: 'team-doing',
      group: 'started',
      source_option_id: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
      display_order: 1,
      color: '#E5484D',
    });
  });
});
