import { describe, expect, it } from 'vitest';
import { mapSelectedOptions } from './record-fields';

describe('mapSelectedOptions', () => {
  it("carries a selected Status option's color from the soup read", () => {
    expect(
      mapSelectedOptions({
        __typename: 'GraphqlSelectOptionPropertyValue',
        optionIds: ['team-doing', 'team-plain'],
        selectedOptions: [
          {
            __typename: 'GraphqlPropertyOption',
            id: 'team-doing',
            group: 'started',
            sourceOptionId: 'in-progress',
            displayOrder: 1,
            color: '#E5484D',
          },
          {
            __typename: 'GraphqlPropertyOption',
            id: 'team-plain',
            group: 'started',
            sourceOptionId: 'in-review',
            displayOrder: 2,
            color: null,
          },
        ],
      })
    ).toEqual([
      {
        id: 'team-doing',
        group: 'started',
        source_option_id: 'in-progress',
        display_order: 1,
        color: '#E5484D',
      },
      {
        id: 'team-plain',
        group: 'started',
        source_option_id: 'in-review',
        display_order: 2,
        color: null,
      },
    ]);
  });
});
