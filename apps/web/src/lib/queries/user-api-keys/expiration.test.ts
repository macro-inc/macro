import { describe, expect, it } from 'vitest';
import {
  formatUserApiKeyExpirationDate,
  isUserApiKeyExpired,
  minCustomExpirationDate,
  resolveUserApiKeyExpiration,
} from './expiration';

const NOW = new Date(2026, 11, 9, 12, 0, 0, 0);

describe('resolveUserApiKeyExpiration', () => {
  it('returns null for no expiration', () => {
    expect(resolveUserApiKeyExpiration('none', '', NOW)).toEqual({
      ok: true,
      expiresAt: null,
    });
  });

  it('computes exact offsets for preset durations', () => {
    const dayMs = 24 * 60 * 60 * 1000;
    expect(resolveUserApiKeyExpiration('7d', '', NOW)).toEqual({
      ok: true,
      expiresAt: new Date(NOW.getTime() + 7 * dayMs).toISOString(),
    });
    expect(resolveUserApiKeyExpiration('30d', '', NOW)).toEqual({
      ok: true,
      expiresAt: new Date(NOW.getTime() + 30 * dayMs).toISOString(),
    });
    expect(resolveUserApiKeyExpiration('90d', '', NOW)).toEqual({
      ok: true,
      expiresAt: new Date(NOW.getTime() + 90 * dayMs).toISOString(),
    });
    expect(resolveUserApiKeyExpiration('365d', '', NOW)).toEqual({
      ok: true,
      expiresAt: new Date(NOW.getTime() + 365 * dayMs).toISOString(),
    });
  });

  it('accepts a future custom calendar date at local end of day', () => {
    const result = resolveUserApiKeyExpiration('custom', '2026-12-10', NOW);
    expect(result).toEqual({
      ok: true,
      expiresAt: new Date(2026, 11, 10, 23, 59, 59, 0).toISOString(),
    });
    expect(resolveUserApiKeyExpiration('custom', '2028-02-29', NOW)).toEqual({
      ok: true,
      expiresAt: new Date(2028, 1, 29, 23, 59, 59, 0).toISOString(),
    });
  });

  it('rejects missing, malformed, rolled-over, today, and past custom dates', () => {
    expect(resolveUserApiKeyExpiration('custom', '', NOW)).toEqual({
      ok: false,
      error: 'Choose an expiration date',
    });
    expect(resolveUserApiKeyExpiration('custom', 'not-a-date', NOW)).toEqual({
      ok: false,
      error: 'Enter a valid expiration date',
    });
    expect(resolveUserApiKeyExpiration('custom', '2027-02-29', NOW)).toEqual({
      ok: false,
      error: 'Enter a valid expiration date',
    });
    expect(resolveUserApiKeyExpiration('custom', '2027-02-31', NOW)).toEqual({
      ok: false,
      error: 'Enter a valid expiration date',
    });
    expect(resolveUserApiKeyExpiration('custom', '2026-12-09', NOW)).toEqual({
      ok: false,
      error: 'Expiration date must be in the future',
    });
    expect(resolveUserApiKeyExpiration('custom', '2026-12-01', NOW)).toEqual({
      ok: false,
      error: 'Expiration date must be in the future',
    });
  });
});

describe('minCustomExpirationDate', () => {
  it('returns tomorrow in local YYYY-MM-DD format across month boundaries', () => {
    expect(minCustomExpirationDate(NOW)).toBe('2026-12-10');
    expect(minCustomExpirationDate(new Date(2026, 11, 31, 18, 0, 0))).toBe(
      '2027-01-01'
    );
  });
});

describe('isUserApiKeyExpired', () => {
  it('treats null, undefined, and unparseable timestamps as non-expired', () => {
    expect(isUserApiKeyExpired(null, NOW)).toBe(false);
    expect(isUserApiKeyExpired(undefined, NOW)).toBe(false);
    expect(isUserApiKeyExpired('not-a-timestamp', NOW)).toBe(false);
  });

  it('returns true at or before now and false strictly after now', () => {
    expect(isUserApiKeyExpired(NOW.toISOString(), NOW)).toBe(true);
    expect(
      isUserApiKeyExpired(new Date(NOW.getTime() - 1000).toISOString(), NOW)
    ).toBe(true);
    expect(
      isUserApiKeyExpired(new Date(NOW.getTime() + 1000).toISOString(), NOW)
    ).toBe(false);
  });
});

describe('formatUserApiKeyExpirationDate', () => {
  it('formats ISO timestamps as short readable dates and preserves invalid strings', () => {
    const formatted = formatUserApiKeyExpirationDate(
      new Date(2027, 0, 8, 12, 0, 0).toISOString(),
      'en-US'
    );
    expect(formatted).toBe('Jan 8, 2027');
    expect(formatUserApiKeyExpirationDate('not-a-timestamp', 'en-US')).toBe(
      'not-a-timestamp'
    );
  });
});
