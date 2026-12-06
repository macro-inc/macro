import { expect, it } from 'vitest';
import {
  buildPropertyDataType,
  propertyTypeLabel,
  propertyTypeTakesMulti,
  propertyTypeTakesOptions,
  uniqueOptionValues,
} from './property-data-type';

it('sends option values trimmed, once each and in order', () => {
  expect(
    buildPropertyDataType('select_string', {
      multi: true,
      optionValues: [' High ', 'Low', '', 'High'],
    })
  ).toEqual({
    type: 'select_string',
    multi: true,
    options: [
      { value: 'High', display_order: 0 },
      { value: 'Low', display_order: 1 },
    ],
  });
});

it('drops number options that do not parse', () => {
  expect(
    buildPropertyDataType('select_number', {
      multi: false,
      optionValues: ['1', 'two', '1.0', '3'],
    })
  ).toEqual({
    type: 'select_number',
    multi: false,
    options: [
      { value: 1, display_order: 0 },
      { value: 3, display_order: 1 },
    ],
  });
});

it('keeps an entity type and sends no multi flag for simple types', () => {
  expect(buildPropertyDataType('entity:USER', { multi: true })).toEqual({
    type: 'entity',
    multi: true,
    specific_type: 'USER',
  });
  expect(buildPropertyDataType('string', { multi: true })).toEqual({
    type: 'string',
  });
});

it('says which types take options or several values', () => {
  expect(propertyTypeTakesOptions('select_number')).toBe(true);
  expect(propertyTypeTakesOptions('entity:USER')).toBe(false);
  expect(propertyTypeTakesMulti('link')).toBe(true);
  expect(propertyTypeTakesMulti('date')).toBe(false);
});

it('names a type as the type picker does', () => {
  expect(
    propertyTypeLabel({ valueType: 'STRING', specificEntityType: null })
  ).toBe('Text');
  expect(
    propertyTypeLabel({ valueType: 'SELECT_STRING', specificEntityType: null })
  ).toBe('Option');
  expect(
    propertyTypeLabel({ valueType: 'ENTITY', specificEntityType: 'USER' })
  ).toBe('User');
});

it('ignores blank option values', () => {
  expect(uniqueOptionValues(['', '  ', 'a'])).toEqual(['a']);
});
