import { describe, expect, it } from 'vitest';
import {
  attributeName,
  formatAttribute,
  normalize,
  parseAttribute,
} from './properties';

describe('properties', () => {
  it('spells attributes in kebab case', () => {
    expect(attributeName('fullWidth')).toBe('full-width');
    expect(attributeName('label')).toBe('label');
  });

  it('reads booleans as present unless "false"', () => {
    const spec = { kind: 'boolean', description: '' } as const;
    expect(parseAttribute(spec, '')).toBe(true);
    expect(parseAttribute(spec, 'false')).toBe(false);
    expect(parseAttribute(spec, null)).toBe(false);
  });

  it('reads numbers, and nonsense as unset', () => {
    const spec = { kind: 'number', description: '' } as const;
    expect(parseAttribute(spec, '4.5')).toBe(4.5);
    expect(parseAttribute(spec, 'many')).toBeUndefined();
    expect(parseAttribute(spec, ' ')).toBeUndefined();
  });

  it('keeps an enumerated string only when it is one of its values', () => {
    const spec = {
      kind: 'string',
      values: ['a', 'b'],
      description: '',
    } as const;
    expect(parseAttribute(spec, 'a')).toBe('a');
    expect(parseAttribute(spec, 'c')).toBeUndefined();
    expect(normalize(spec, 'b')).toBe('b');
    expect(normalize(spec, 'z')).toBeUndefined();
  });

  it('reads JSON, and broken JSON as unset', () => {
    const spec = { kind: 'json', description: '' } as const;
    expect(parseAttribute(spec, '[1,2]')).toEqual([1, 2]);
    expect(parseAttribute(spec, '[1,')).toBeUndefined();
  });

  it('writes attributes back in their HTML form', () => {
    expect(formatAttribute('boolean', true)).toBe('');
    expect(formatAttribute('boolean', false)).toBeNull();
    expect(formatAttribute('number', 3)).toBe('3');
    expect(formatAttribute('json', { a: 1 })).toBe('{"a":1}');
    expect(formatAttribute('string', undefined)).toBeNull();
  });
});
