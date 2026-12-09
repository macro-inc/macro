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

it('keeps uncopied company deal fields read-only without freezing the same field on other entities', () => {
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

it('restores definition ownership on GraphQL-loaded selects so team Deal Stage stays frozen on companies', () => {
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
  ];
  const optionsByDefinition = new Map<string, PropertyOption[]>([
    [field.propertyDefinitionId, [stageOption]],
  ]);
  const ownersByDefinition = new Map<string, PropertyOwner>([
    [field.propertyDefinitionId, field.owner],
    [userDealStageId, { scope: 'user', user_id: 'macro|ada@example.com' }],
  ]);

  const resolved = withDefinitionOptions(
    graphqlProperties,
    optionsByDefinition,
    ownersByDefinition
  );

  expect(isFrozenCompanyDealField('COMPANY', resolved[0])).toBe(true);
  expect(isUnresolvedCompanyDealField('COMPANY', resolved[0])).toBe(false);
  expect(hasUnresolvedPropertyOwner(resolved[0])).toBe(false);
  expect(resolved[0].options).toEqual([stageOption]);
  expect(isFrozenCompanyDealField('COMPANY', resolved[1])).toBe(false);
  expect(isReadOnlyCompanyDealField('COMPANY', resolved[1])).toBe(false);
  expect(hasUnresolvedPropertyOwner(resolved[1])).toBe(false);
  expect(resolved[1].owner).toEqual({
    scope: 'user',
    user_id: 'macro|ada@example.com',
  });
  // Stable reference when options and owners already match.
  expect(
    withDefinitionOptions(resolved, optionsByDefinition, ownersByDefinition)
  ).toBe(resolved);
});

it('keeps unresolved company Deal Stage read-only when the catalog fails while leaving other fields editable', () => {
  const unresolvedDealStage: Property = {
    propertyId: 'prop-deal-stage',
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
  const customSelect: Property = {
    ...unresolvedDealStage,
    propertyId: 'prop-tier',
    propertyDefinitionId: '01970000-0000-7000-8000-000000000019',
    displayName: 'Tier',
  };
  const systemStage: Property = {
    ...unresolvedDealStage,
    propertyId: 'prop-sys-stage',
    propertyDefinitionId: '00000001-0000-0000-0000-000000000010',
    displayName: 'Stage',
    isSystemProperty: true,
  };

  // Failed catalog read with nothing cached: empty options and owners maps.
  const unresolved = withDefinitionOptions(
    [unresolvedDealStage, customSelect, systemStage],
    new Map(),
    new Map()
  );

  expect(hasUnresolvedPropertyOwner(unresolved[0])).toBe(true);
  expect(isFrozenCompanyDealField('COMPANY', unresolved[0])).toBe(false);
  expect(isUnresolvedCompanyDealField('COMPANY', unresolved[0])).toBe(true);
  expect(isReadOnlyCompanyDealField('COMPANY', unresolved[0])).toBe(true);
  expect(isReadOnlyCompanyDealField('CONTACT', unresolved[0])).toBe(false);

  // Unrelated custom fields stay editable even when ownership is unresolved.
  expect(isReadOnlyCompanyDealField('COMPANY', unresolved[1])).toBe(false);

  // System Stage has known system ownership and stays frozen regardless.
  expect(hasUnresolvedPropertyOwner(unresolved[2])).toBe(false);
  expect(isFrozenCompanyDealField('COMPANY', unresolved[2])).toBe(true);
  expect(isUnresolvedCompanyDealField('COMPANY', unresolved[2])).toBe(false);

  // Once the catalog confirms user ownership, Deal Stage becomes editable.
  const confirmedUser = withDefinitionOptions(
    unresolved,
    new Map(),
    new Map([
      [
        unresolvedDealStage.propertyDefinitionId,
        { scope: 'user', user_id: 'macro|ada@example.com' },
      ],
    ])
  );
  expect(hasUnresolvedPropertyOwner(confirmedUser[0])).toBe(false);
  expect(isReadOnlyCompanyDealField('COMPANY', confirmedUser[0])).toBe(false);
});
