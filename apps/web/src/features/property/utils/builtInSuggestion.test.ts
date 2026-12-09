import type { PropertyOwner } from '@service-properties/generated/schemas/propertyOwner';
import { expect, it } from 'vitest';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property, PropertyOption } from '../types';
import {
  builtInPropertyNamed,
  builtInPropertySuggestion,
} from './builtInSuggestion';
import {
  hasUnresolvedPropertyOwner,
  isFrozenCompanyDealDefinition,
  isFrozenCompanyDealField,
  isReadOnlyCompanyDealField,
  isUnresolvedCompanyDealField,
  omitLegacyCompanyDealFields,
} from './company-deal-fields';
import { withDefinitionOptions } from './select-options';

it('suggests the built-in property a look-alike name duplicates', () => {
  expect(builtInPropertySuggestion('Contact')?.propertyDefinitionId).toBe(
    SYSTEM_PROPERTY_IDS.CONTACTS
  );
  expect(builtInPropertySuggestion('  CONTACTS ')?.propertyDefinitionId).toBe(
    SYSTEM_PROPERTY_IDS.CONTACTS
  );
  expect(builtInPropertySuggestion('company')?.propertyDefinitionId).toBe(
    SYSTEM_PROPERTY_IDS.COMPANIES
  );
  // A customer is a company in the CRM.
  expect(builtInPropertySuggestion('Customer')?.propertyDefinitionId).toBe(
    SYSTEM_PROPERTY_IDS.COMPANIES
  );
});

it('leaves other names alone', () => {
  expect(builtInPropertySuggestion('')).toBeUndefined();
  expect(builtInPropertySuggestion('Contact owner')).toBeUndefined();
  expect(builtInPropertySuggestion('Customer tier')).toBeUndefined();
  // Not a key of the lookup: an object's own machinery must not match.
  expect(builtInPropertySuggestion('constructor')).toBeUndefined();
});

it('finds the built-in property that owns a name, whatever its case', () => {
  const definitions = [
    { id: 'contacts', display_name: 'Contacts', is_system: true },
    { id: 'due', display_name: 'Due Date', is_system: true },
    { id: 'mine', display_name: 'Region', is_system: false },
  ];

  expect(builtInPropertyNamed('contacts', definitions)?.id).toBe('contacts');
  expect(builtInPropertyNamed('  DUE DATE ', definitions)?.id).toBe('due');
  // The whole name has to match, and only built-in properties reserve one.
  expect(builtInPropertyNamed('Contact', definitions)).toBeUndefined();
  expect(builtInPropertyNamed('Region', definitions)).toBeUndefined();
  expect(builtInPropertyNamed('', definitions)).toBeUndefined();
});

const field = {
  propertyDefinitionId: '01970000-0000-7000-8000-000000000001',
  owner: {
    scope: 'team' as const,
    team_id: '01970000-0000-7000-8000-000000000002',
  },
  displayName: 'Deal Stage',
  valueType: 'SELECT_STRING' as const,
  isMultiSelect: false,
};

it('identifies legacy company deal fields without matching the same field on other entities', () => {
  expect(isFrozenCompanyDealField('COMPANY', field)).toBe(true);
  expect(isFrozenCompanyDealField('CONTACT', field)).toBe(false);
  expect(isFrozenCompanyDealField('DOCUMENT', field)).toBe(false);
  for (const id of [
    '00000001-0000-0000-0000-000000000010',
    '00000001-0000-0000-0000-000000000011',
    '00000001-0000-0000-0000-000000000012',
  ]) {
    expect(
      isFrozenCompanyDealField('COMPANY', {
        ...field,
        propertyDefinitionId: id,
        displayName: 'Renamed',
      })
    ).toBe(true);
  }
});

it('preserves editable custom company fields that are not covered by the write freeze', () => {
  expect(
    isFrozenCompanyDealField('COMPANY', { ...field, isMultiSelect: true })
  ).toBe(false);
  expect(
    isFrozenCompanyDealField('COMPANY', { ...field, valueType: 'STRING' })
  ).toBe(false);
  expect(
    isFrozenCompanyDealField('COMPANY', {
      ...field,
      owner: { scope: 'user', user_id: 'user@example.com' },
    })
  ).toBe(false);
  expect(
    isFrozenCompanyDealDefinition('COMPANY', {
      id: field.propertyDefinitionId,
      owner: field.owner,
      displayName: field.displayName,
      valueType: 'TAG',
      isMultiSelect: false,
    })
  ).toBe(false);
  expect(
    isFrozenCompanyDealDefinition(undefined, {
      id: field.propertyDefinitionId,
      owner: field.owner,
      displayName: field.displayName,
      valueType: field.valueType,
      isMultiSelect: false,
    })
  ).toBe(false);
});

it('restores definition ownership on GraphQL-loaded selects and omits legacy company deal fields from company Properties', () => {
  const stageOption: PropertyOption = {
    id: '01970000-0000-7000-8000-000000000010',
    property_definition_id: field.propertyDefinitionId,
    display_order: 0,
    value: { type: 'string', value: 'Discovery' },
    color: null,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  };
  const userDealStageId = '01970000-0000-7000-8000-000000000009';
  const regionId = '01970000-0000-7000-8000-000000000019';
  const graphqlProperties: Property[] = [
    {
      propertyId: 'prop-team-stage',
      propertyDefinitionId: field.propertyDefinitionId,
      displayName: 'Deal Stage',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isSystemProperty: false,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      value: [stageOption.id],
    },
    {
      propertyId: 'prop-sys-stage',
      propertyDefinitionId: '00000001-0000-0000-0000-000000000010',
      displayName: 'Stage',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isSystemProperty: true,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      value: ['opt-sys'],
    },
    {
      propertyId: 'prop-sys-owner',
      propertyDefinitionId: '00000001-0000-0000-0000-000000000011',
      displayName: 'Owner',
      valueType: 'ENTITY',
      isMultiSelect: false,
      isSystemProperty: true,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      value: [],
    },
    {
      propertyId: 'prop-sys-revenue',
      propertyDefinitionId: '00000001-0000-0000-0000-000000000012',
      displayName: 'Revenue',
      valueType: 'NUMBER',
      isMultiSelect: false,
      isSystemProperty: true,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      value: 500,
    },
    {
      propertyId: 'prop-user-stage',
      propertyDefinitionId: userDealStageId,
      displayName: 'Deal Stage',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
      isSystemProperty: false,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      value: ['opt-1'],
    },
    {
      propertyId: 'prop-region',
      propertyDefinitionId: regionId,
      displayName: 'Region',
      valueType: 'STRING',
      isMultiSelect: false,
      isSystemProperty: false,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      value: 'North',
    },
  ];
  const optionsByDefinition = new Map<string, PropertyOption[]>([
    [field.propertyDefinitionId, [stageOption]],
  ]);
  const ownersByDefinition = new Map<string, PropertyOwner>([
    [field.propertyDefinitionId, field.owner],
    [userDealStageId, { scope: 'user', user_id: 'macro|ada@example.com' }],
    [regionId, field.owner],
  ]);

  const resolved = withDefinitionOptions(
    graphqlProperties,
    optionsByDefinition,
    ownersByDefinition
  );

  expect(resolved[0].options).toEqual([stageOption]);
  expect(resolved[0].owner).toEqual(field.owner);
  expect(resolved[4].owner).toEqual({
    scope: 'user',
    user_id: 'macro|ada@example.com',
  });
  // Stable reference when options and owners already match.
  expect(
    withDefinitionOptions(resolved, optionsByDefinition, ownersByDefinition)
  ).toBe(resolved);

  // On companies, omitLegacyCompanyDealFields omits every frozen company deal
  // field (system Stage, Owner, Revenue and any team single-select Deal Stage,
  // regardless of any retirement ledger) while keeping user-owned Deal Stage
  // and ordinary custom properties. Non-company entities keep every field.
  expect(
    omitLegacyCompanyDealFields('COMPANY', resolved).map(
      (property) => property.propertyDefinitionId
    )
  ).toEqual([userDealStageId, regionId]);
  for (const entityType of [
    'CONTACT',
    'DOCUMENT',
    'TASK',
    'DATABASE_ROW',
  ] as const) {
    expect(
      omitLegacyCompanyDealFields(entityType, resolved).map(
        (property) => property.propertyDefinitionId
      )
    ).toEqual(resolved.map((property) => property.propertyDefinitionId));
  }
});

it('keeps unresolved company Deal Stage read-only when the definition catalog fails to resolve ownership', () => {
  const unresolvedDealStage: Property = {
    propertyId: 'prop-unresolved-stage',
    propertyDefinitionId: field.propertyDefinitionId,
    displayName: 'Deal Stage',
    valueType: 'SELECT_STRING',
    isMultiSelect: false,
    isSystemProperty: false,
    owner: { scope: 'system' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
    value: ['opt-1'],
  };
  const confirmedTeamDealStage: Property = {
    ...unresolvedDealStage,
    owner: field.owner,
  };
  const confirmedUserDealStage: Property = {
    ...unresolvedDealStage,
    owner: { scope: 'user', user_id: 'macro|ada@example.com' },
  };
  const unresolvedCustomField: Property = {
    ...unresolvedDealStage,
    propertyDefinitionId: '01970000-0000-7000-8000-000000000020',
    displayName: 'Region',
  };
  const systemStage: Property = {
    ...unresolvedDealStage,
    propertyDefinitionId: '00000001-0000-0000-0000-000000000010',
    displayName: 'Stage',
    isSystemProperty: true,
    owner: { scope: 'system' },
  };

  expect(hasUnresolvedPropertyOwner(unresolvedDealStage)).toBe(true);
  expect(hasUnresolvedPropertyOwner(confirmedTeamDealStage)).toBe(false);
  expect(hasUnresolvedPropertyOwner(confirmedUserDealStage)).toBe(false);
  expect(hasUnresolvedPropertyOwner(systemStage)).toBe(false);

  // Unresolved company Deal Stage stays read-only until catalog confirms owner.
  expect(isUnresolvedCompanyDealField('COMPANY', unresolvedDealStage)).toBe(
    true
  );
  expect(isReadOnlyCompanyDealField('COMPANY', unresolvedDealStage)).toBe(true);
  // Confirmed team Deal Stage stays read-only; confirmed user Deal Stage is editable.
  expect(isUnresolvedCompanyDealField('COMPANY', confirmedTeamDealStage)).toBe(
    false
  );
  expect(isReadOnlyCompanyDealField('COMPANY', confirmedTeamDealStage)).toBe(
    true
  );
  expect(isReadOnlyCompanyDealField('COMPANY', confirmedUserDealStage)).toBe(
    false
  );
  // System deal fields stay read-only; unrelated unresolved custom fields stay editable.
  expect(isReadOnlyCompanyDealField('COMPANY', systemStage)).toBe(true);
  expect(isReadOnlyCompanyDealField('COMPANY', unresolvedCustomField)).toBe(
    false
  );
  expect(
    isReadOnlyCompanyDealField('COMPANY', {
      ...unresolvedDealStage,
      isMultiSelect: true,
    })
  ).toBe(false);
  // Non-company entities never treat unresolved Deal Stage as read-only.
  for (const entityType of [
    'CONTACT',
    'DOCUMENT',
    'TASK',
    'DATABASE_ROW',
  ] as const) {
    expect(isUnresolvedCompanyDealField(entityType, unresolvedDealStage)).toBe(
      false
    );
    expect(isReadOnlyCompanyDealField(entityType, unresolvedDealStage)).toBe(
      false
    );
  }
});
