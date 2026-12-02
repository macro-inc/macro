import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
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

  it('retains unresolved status IDs rather than dropping historical selections', () => {
    const statusDefinition = { ...definition, id: SYSTEM_PROPERTY_IDS.STATUS };
    const value = {
      type: 'SelectOption',
      value: ['opt-done', 'missing-status'],
    };

    expect(selectOptionEntries(value, statusDefinition)).toEqual([
      { id: 'opt-done', label: 'Completed', color: null },
      { id: 'missing-status', label: 'Unavailable status', color: null },
    ]);
    expect(propertyValueLabel(value, statusDefinition)).toBe(
      'Completed, Unavailable status'
    );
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
