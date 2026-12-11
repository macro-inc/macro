import { describe, expect, it } from 'vitest';
import type {
  BooleanProperty,
  NumberProperty,
  PropertyDefinitionDomain,
  StringProperty,
} from '../types';
import {
  getExistingBooleanValue,
  getExistingTextOrNumberValue,
  isScalarPropertyType,
  parseScalarNumber,
  resolveScalarSubmit,
} from './scalar-value';

const BASE_PROPERTY = {
  propertyId: 'prop-1',
  propertyDefinitionId: 'def-1',
  displayName: 'Field',
  isMultiSelect: false,
  owner: { scope: 'team' as const, team_id: 'team-1' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
};

describe('isScalarPropertyType', () => {
  it('identifies STRING, NUMBER, and BOOLEAN as scalar types', () => {
    expect(isScalarPropertyType('STRING')).toBe(true);
    expect(isScalarPropertyType('NUMBER')).toBe(true);
    expect(isScalarPropertyType('BOOLEAN')).toBe(true);
    expect(isScalarPropertyType('DATE')).toBe(false);
    expect(isScalarPropertyType('LINK')).toBe(false);
    expect(isScalarPropertyType('SELECT_STRING')).toBe(false);
    expect(isScalarPropertyType('ENTITY')).toBe(false);
    expect(isScalarPropertyType(undefined)).toBe(false);
  });
});

describe('parseScalarNumber', () => {
  it('parses finite integers, signed numbers, scientific notation, and decimals rounded to 4 places', () => {
    expect(parseScalarNumber('42')).toBe(42);
    expect(parseScalarNumber('  -12.5  ')).toBe(-12.5);
    expect(parseScalarNumber('+2.46819')).toBe(2.4682);
    expect(parseScalarNumber('.5')).toBe(0.5);
    expect(parseScalarNumber('5.')).toBe(5);
    expect(parseScalarNumber('1e5')).toBe(100000);
    expect(parseScalarNumber('1e21')).toBe(1e21);
    expect(parseScalarNumber('0')).toBe(0);
    expect(parseScalarNumber('-0')).toBe(0);
    expect(Object.is(parseScalarNumber('-0'), 0)).toBe(true);
  });

  it('rejects empty, trailing text, hex, multiple decimals, and non-finite inputs', () => {
    expect(parseScalarNumber('')).toBeNull();
    expect(parseScalarNumber('   ')).toBeNull();
    expect(parseScalarNumber('abc')).toBeNull();
    expect(parseScalarNumber('12px')).toBeNull();
    expect(parseScalarNumber('1.2.3')).toBeNull();
    expect(parseScalarNumber('0x10')).toBeNull();
    expect(parseScalarNumber('Infinity')).toBeNull();
    expect(parseScalarNumber('NaN')).toBeNull();
    expect(parseScalarNumber('1e999')).toBeNull();
  });
});

describe('resolveScalarSubmit', () => {
  it('saves trimmed strings and clears only when an existing value is present', () => {
    expect(
      resolveScalarSubmit({
        valueType: 'STRING',
        rawValue: '   ',
        hasExistingValue: false,
      })
    ).toEqual({ kind: 'empty' });

    expect(
      resolveScalarSubmit({
        valueType: 'STRING',
        rawValue: '   ',
        hasExistingValue: true,
      })
    ).toEqual({
      kind: 'clear',
      apiValue: { valueType: 'STRING', value: null },
    });

    expect(
      resolveScalarSubmit({
        valueType: 'STRING',
        rawValue: '  Plumbus  ',
        hasExistingValue: false,
      })
    ).toEqual({
      kind: 'save',
      apiValue: { valueType: 'STRING', value: 'Plumbus' },
    });
  });

  it('validates, saves, and clears number inputs', () => {
    expect(
      resolveScalarSubmit({
        valueType: 'NUMBER',
        rawValue: '',
        hasExistingValue: false,
      })
    ).toEqual({ kind: 'empty' });

    expect(
      resolveScalarSubmit({
        valueType: 'NUMBER',
        rawValue: '',
        hasExistingValue: true,
      })
    ).toEqual({
      kind: 'clear',
      apiValue: { valueType: 'NUMBER', value: null },
    });

    expect(
      resolveScalarSubmit({
        valueType: 'NUMBER',
        rawValue: '-',
        hasExistingValue: false,
      })
    ).toEqual({ kind: 'incomplete', message: 'Enter a valid number' });

    expect(
      resolveScalarSubmit({
        valueType: 'NUMBER',
        rawValue: '.',
        hasExistingValue: false,
      })
    ).toEqual({ kind: 'incomplete', message: 'Enter a valid number' });

    expect(
      resolveScalarSubmit({
        valueType: 'NUMBER',
        rawValue: '12px',
        hasExistingValue: false,
      })
    ).toEqual({ kind: 'invalid', message: 'Enter a valid number' });

    expect(
      resolveScalarSubmit({
        valueType: 'NUMBER',
        rawValue: '0',
        hasExistingValue: false,
      })
    ).toEqual({
      kind: 'save',
      apiValue: { valueType: 'NUMBER', value: 0 },
    });
  });
});

describe('existing scalar extractors', () => {
  it('handles populated values, falsy zero/false, empty strings, and definitions', () => {
    const strProp: StringProperty = {
      ...BASE_PROPERTY,
      valueType: 'STRING',
      value: 'hello',
    };
    const emptyStrProp: StringProperty = {
      ...BASE_PROPERTY,
      valueType: 'STRING',
      value: '',
    };
    const zeroProp: NumberProperty = {
      ...BASE_PROPERTY,
      valueType: 'NUMBER',
      value: 0,
    };
    const falseProp: BooleanProperty = {
      ...BASE_PROPERTY,
      valueType: 'BOOLEAN',
      value: false,
    };
    const definition: PropertyDefinitionDomain = {
      id: 'def-1',
      displayName: 'Field',
      valueType: 'STRING',
      isMultiSelect: false,
      isMetadata: false,
      isSystem: false,
      owner: { scope: 'team', team_id: 'team-1' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
    };

    expect(getExistingTextOrNumberValue(strProp)).toBe('hello');
    expect(getExistingTextOrNumberValue(emptyStrProp)).toBeNull();
    expect(getExistingTextOrNumberValue(zeroProp)).toBe(0);
    expect(getExistingTextOrNumberValue(definition)).toBeNull();
    expect(getExistingBooleanValue(falseProp)).toBe(false);
    expect(getExistingBooleanValue(definition)).toBeNull();
  });
});
