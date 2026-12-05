import { expect, it } from 'vitest';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import {
  builtInPropertyNamed,
  builtInPropertySuggestion,
} from './builtInSuggestion';
import { isFrozenCompanyDealField } from './company-deal-fields';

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
});
