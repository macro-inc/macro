import { expect, it } from 'vitest';
import type { Property } from '../../types';
import { takenDefinitionIds } from './taken-definitions';

function property(propertyId: string, propertyDefinitionId: string): Property {
  return {
    propertyId,
    propertyDefinitionId,
    displayName: propertyDefinitionId,
    isMultiSelect: false,
    isMetadata: false,
    isSystemProperty: false,
    valueType: 'STRING',
    value: null,
    owner: { scope: 'system' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
  } as Property;
}

const PROPERTIES = [
  property('a1', 'pinned-def'),
  property('a2', 'unpinned-def'),
  property('pending:blocking', 'blocking-def'),
];

it('offers unpinned assignments again on a row that can pin them', () => {
  expect(
    takenDefinitionIds(PROPERTIES, {
      pinnedPropertyIds: ['a1'],
      canPin: true,
      hiddenDefinitionIds: ['hidden-def'],
    })
  ).toEqual(['pinned-def', 'hidden-def']);
});

it('leaves out everything shown where nothing can be pinned', () => {
  expect(
    takenDefinitionIds(PROPERTIES, {
      pinnedPropertyIds: ['a1'],
      canPin: false,
      hiddenDefinitionIds: [],
    })
  ).toEqual(['pinned-def', 'unpinned-def', 'blocking-def']);
});
