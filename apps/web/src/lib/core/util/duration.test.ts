import { describe, expect, it } from 'vitest';
import { formatDuration } from './duration';

describe('formatDuration', () => {
  it('writes hours and minutes in the shortest units', () => {
    expect([5, 30, 60, 75, 480].map((m) => formatDuration(m, 'en'))).toEqual([
      '5m',
      '30m',
      '1h',
      '1h 15m',
      '8h',
    ]);
  });

  it('follows the locale', () => {
    expect(formatDuration(75, 'de')).toBe('1 Std., 15 Min.');
    expect(formatDuration(75, 'ja')).toBe('1h15m');
  });
});
