import { describe, expect, it, vi } from 'vitest';

vi.mock('@entity', () => ({ isTaskEntity: () => false }));

import {
  getPropertyDataTypeDropdownOptions,
  getPropertyDefinitionTypeDisplay,
} from './display';
import {
  entityTypeToItemType,
  macroEntityToPropertyEntityType,
  parseEntityType,
} from './entityConversion';

describe('entityTypeToItemType', () => {
  it('has no preview for an entity type a newer service added', () => {
    const fromNewerService = JSON.parse('"AGENT_SESSION"');

    expect(entityTypeToItemType(fromNewerService)).toBeUndefined();
  });

  it('previews a call record as a call', () => {
    expect(entityTypeToItemType('CALL_RECORD')).toBe('call');
  });

  it('previews a database row as a database_row', () => {
    expect(entityTypeToItemType('DATABASE_ROW')).toBe('database_row');
  });
});

describe('parseEntityType', () => {
  it('accepts a properties-service entity type', () => {
    expect(parseEntityType('CONTACT')).toBe('CONTACT');
    expect(parseEntityType('DATABASE_ROW')).toBe('DATABASE_ROW');
  });

  it('offers Database row in property creation dropdown options', () => {
    const options = getPropertyDataTypeDropdownOptions();
    expect(options).toContainEqual({
      value: 'entity:DATABASE_ROW',
      label: 'Database row',
    });
    expect(
      getPropertyDefinitionTypeDisplay({
        dataType: 'ENTITY',
        specificEntityType: 'DATABASE_ROW',
        isMultiSelect: false,
      })
    ).toBe('Single-Select Database row');
    expect(
      getPropertyDefinitionTypeDisplay({
        dataType: 'ENTITY',
        specificEntityType: 'DATABASE_ROW',
        isMultiSelect: true,
      })
    ).toBe('Multi-Select Database row');
  });

  it('rejects an entity type the properties service does not have', () => {
    expect(parseEntityType('AGENT_SESSION')).toBeUndefined();
  });
});

it('notification-only Team is rejected as a property mutation target', () => {
  expect(() =>
    macroEntityToPropertyEntityType({
      type: 'team',
      id: 'team-1',
      name: 'Synthetic team',
      ownerId: 'viewer',
    })
  ).toThrow();
});
