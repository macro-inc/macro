import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { PropertyDefinitionDomain } from '@property/types';
import { describe, expect, it } from 'vitest';
import {
  propertyEntityReferences,
  propertyValueLabel,
  selectOptionEntries,
} from './property-value';

const definition = {
  id: 'def-1',
  displayName: 'Status',
  options: [
    {
      id: 'opt-in-progress',
      value: { type: 'string', value: 'In Progress' },
    },
    { id: 'opt-done', value: { type: 'string', value: 'Completed' } },
  ],
} as unknown as PropertyDefinitionDomain;

describe('propertyValueLabel', () => {
  it('validates stored references before a host resolves their names', () => {
    expect(
      propertyEntityReferences({
        type: 'EntityReference',
        value: [{ entity_type: 'USER', entity_id: 'macro|bob@example.com' }],
      })
    ).toEqual([{ id: 'macro|bob@example.com', type: 'USER' }]);
    expect(
      propertyEntityReferences({ type: 'EntityReference', value: [null] })
    ).toBeUndefined();
    expect(
      propertyEntityReferences({
        type: 'EntityReference',
        value: [{ entity_type: 'USER', entity_id: 123 }],
      })
    ).toBeUndefined();
    expect(
      propertyEntityReferences({
        type: 'String',
        value: 'macro|bob@example.com',
      })
    ).toBeUndefined();
  });
  it('resolves select option ids to their option names', () => {
    expect(
      propertyValueLabel(
        { type: 'SelectOption', value: ['opt-done'] },
        definition
      )
    ).toBe('Completed');
    expect(
      propertyValueLabel(
        { type: 'SelectOption', value: ['opt-in-progress', 'opt-done'] },
        definition
      )
    ).toBe('In Progress, Completed');
  });

  it('labels scalar values without a definition', () => {
    expect(
      propertyValueLabel({ type: 'String', value: 'hello' }, undefined)
    ).toBe('hello');
    expect(
      propertyValueLabel({ type: 'Boolean', value: true }, undefined)
    ).toBe('True');
    expect(propertyValueLabel({ type: 'Number', value: 42 }, undefined)).toBe(
      '42'
    );
  });

  it('returns undefined for unknown shapes instead of raw ids', () => {
    expect(propertyValueLabel(null, definition)).toBeUndefined();
    expect(propertyValueLabel('garbage', definition)).toBeUndefined();
    expect(
      propertyValueLabel(
        { type: 'SelectOption', value: ['missing-option'] },
        definition
      )
    ).toBeUndefined();
  });
});

describe('selectOptionEntries', () => {
  it("gives a Status option's pill its own color", () => {
    const status: PropertyDefinitionDomain = {
      id: SYSTEM_PROPERTY_IDS.STATUS,
      displayName: 'Status',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isMetadata: false,
      isSystem: true,
      owner: { scope: 'system' },
      options: [
        {
          id: 'team-doing',
          property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
          value: { type: 'string', value: 'Doing' },
          display_order: 1,
          color: '#E5484D',
          group: 'started',
          source_option_id: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
          created_at: '',
          updated_at: '',
        },
      ],
      createdAt: new Date(0),
      updatedAt: new Date(0),
    };

    expect(
      selectOptionEntries(
        { type: 'SelectOption', value: ['team-doing'] },
        status
      )
    ).toEqual([
      expect.objectContaining({
        color: '#E5484D',
        status: expect.objectContaining({ id: 'team-doing', color: '#E5484D' }),
      }),
    ]);
  });
});
