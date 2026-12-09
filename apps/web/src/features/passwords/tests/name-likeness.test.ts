import { describe, expect, it } from 'vitest';
import { nameLikeness, RESEMBLANCE } from '../core/name-likeness';

describe('nameLikeness', () => {
  it('finds a name a search misspells or holds, as the vault search does', () => {
    expect(nameLikeness('gogle', 'google')).toBeGreaterThanOrEqual(RESEMBLANCE);
    expect(
      nameLikeness('google acct', 'google https://accounts.example')
    ).toBeGreaterThanOrEqual(RESEMBLANCE);
    expect(nameLikeness('gogle', 'work stripe google')).toBeGreaterThanOrEqual(
      RESEMBLANCE
    );
  });

  it('does not find an unrelated name', () => {
    expect(nameLikeness('stripe', 'google')).toBeLessThan(RESEMBLANCE);
    expect(nameLikeness('zzqx', 'google')).toBeLessThan(RESEMBLANCE);
    expect(nameLikeness('', 'google')).toBe(0);
  });
});
