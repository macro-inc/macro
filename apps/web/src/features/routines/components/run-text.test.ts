import { describe, expect, it } from 'vitest';
import { callsText } from './run-text';

describe('callsText', () => {
  it('counts writes and reads when a step made both', () => {
    expect(callsText({ calls: 30, writes: 2, reads: 28 })).toBe(
      '30 calls · 2 writes, 28 reads'
    );
  });

  it('names only the kind a step made', () => {
    expect(callsText({ calls: 2, writes: 0, reads: 2 })).toBe('2 reads');
    expect(callsText({ calls: 1, writes: 1, reads: 0 })).toBe('1 write');
    expect(callsText({ calls: 0, writes: 0, reads: 0 })).toBe(
      '0 calls · 0 writes, 0 reads'
    );
  });
});
