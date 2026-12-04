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
    expect(formatDuration(30, 'de')).toBe('30 Min.');
    expect(formatDuration(75, 'ja')).toBe('1h15m');
  });

  it('spells the units out when asked', () => {
    expect(formatDuration(75, 'en', 'long')).toBe('1 hour, 15 minutes');
    expect(formatDuration(30, 'en', 'long')).toBe('30 minutes');
  });
});
