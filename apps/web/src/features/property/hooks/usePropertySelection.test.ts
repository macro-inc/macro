import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { createRoot } from 'solid-js';
import { expect, it } from 'vitest';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { PropertyDefinitionDomain } from '../types';
import { usePropertySelection } from './usePropertySelection';

function definition(
  id: string,
  displayName: string,
  valueType: PropertyDefinitionDomain['valueType'],
  overrides: Partial<PropertyDefinitionDomain> = {}
): PropertyDefinitionDomain {
  return {
    id,
    displayName,
    valueType,
    isMultiSelect: false,
    isMetadata: false,
    isSystem: true,
    owner: { scope: 'system' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
    ...overrides,
  };
}

it('never offers properties that are set elsewhere or computed', () => {
  const effort = definition('effort', 'Effort', 'NUMBER');
  const names = createRoot((dispose) => {
    const { filteredProperties } = usePropertySelection(
      () => [],
      () => [
        effort,
        definition(SYSTEM_PROPERTY_IDS.START_DATE, 'Start Date', 'DATE'),
        definition(SYSTEM_PROPERTY_IDS.TIME_LOGGED, 'Time logged', 'NUMBER'),
      ]
    );
    const result = filteredProperties().map((property) => property.displayName);
    dispose();
    return result;
  });
  expect(names).toEqual(['Effort']);
});

it('finds the dependency property by its earlier name', () => {
  const names = createRoot((dispose) => {
    const { filteredProperties } = usePropertySelection(
      () => [],
      () => [
        definition(SYSTEM_PROPERTY_IDS.DEPENDS_ON, 'Blocked by', 'ENTITY'),
        definition('effort', 'Effort', 'NUMBER'),
      ],
      () => 'Depends on'
    );
    const result = filteredProperties().map((property) => property.displayName);
    dispose();
    return result;
  });
  expect(names).toEqual(['Blocked by']);
});

it('omits frozen deal fields when adding properties to a company but keeps them for other entities', () => {
  const teamDealStage = definition(
    '01970000-0000-7000-8000-000000000001',
    'Deal Stage',
    'SELECT_STRING',
    {
      isSystem: false,
      owner: { scope: 'team', team_id: 'team-1' },
    }
  );
  const userDealStage = definition(
    '01970000-0000-7000-8000-000000000002',
    'Deal Stage',
    'SELECT_STRING',
    {
      isSystem: false,
      owner: { scope: 'user', user_id: 'macro|ada@example.com' },
    }
  );
  const systemStage = definition(
    '00000001-0000-0000-0000-000000000010',
    'Stage',
    'SELECT_STRING'
  );
  const industry = definition(
    '01970000-0000-7000-8000-000000000003',
    'Industry',
    'STRING',
    {
      isSystem: false,
      owner: { scope: 'team', team_id: 'team-1' },
    }
  );
  const catalog = [teamDealStage, userDealStage, systemStage, industry];
  const offeredFor = (entityType: EntityType) =>
    createRoot((dispose) => {
      const { filteredProperties } = usePropertySelection(
        () => [],
        () => catalog,
        undefined,
        undefined,
        () => entityType
      );
      const result = filteredProperties().map((property) => property.id);
      dispose();
      return result;
    });

  expect(offeredFor('COMPANY')).toEqual([userDealStage.id, industry.id]);
  expect(offeredFor('CONTACT')).toEqual(catalog.map((property) => property.id));
});
