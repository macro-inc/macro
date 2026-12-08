import { describe, expect, test } from 'bun:test';
import { memoryCredentials } from '../index.ts';

describe('memoryCredentials', () => {
  test('gets, sets and lists, and refuses missing or empty ones', async () => {
    const credentials = memoryCredentials({ a: '1', empty: '' });
    expect(await credentials.get('a')).toBe('1');
    expect(credentials.get('empty')).rejects.toThrow(
      'no credential named empty'
    );
    expect(await credentials.has('b')).toBe(false);
    await credentials.set('b', '2');
    expect(await credentials.get('b')).toBe('2');
    expect(await credentials.names()).toEqual(['a', 'b', 'empty']);
  });
});
