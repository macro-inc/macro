import { describe, expect, it } from 'vitest';
import {
  DEFAULT_AUTO_RELOAD,
  describeShare,
  monthlyUsagePercent,
  parseDollarInput,
  validateAutoReload,
} from './usage';

describe('monthly usage', () => {
  it('measures included usage and clamps usage beyond the allowance', () => {
    expect(monthlyUsagePercent(1_000, 4_000)).toBe(25);
    expect(monthlyUsagePercent(6_000, 4_000)).toBe(100);
    expect(monthlyUsagePercent(0, 0)).toBe(0);
    expect(monthlyUsagePercent(100, 0)).toBe(100);
  });
});

describe('dollar inputs', () => {
  it('preserves cents and rejects fractional cents, exponents and invalid amounts', () => {
    expect(parseDollarInput('25')).toBe(2_500);
    expect(parseDollarInput(' 50.01 ')).toBe(5_001);
    expect(parseDollarInput('10.1')).toBe(1_010);
    for (const value of [
      '',
      '0',
      '-10',
      '1e2',
      '25.001',
      'NaN',
      '999999999999999999',
    ]) {
      expect(parseDollarInput(value)).toBeUndefined();
    }
  });
});

describe('Auto-Reload validation', () => {
  it('requires the target to exceed the minimum by the smallest chargeable reload', () => {
    expect(
      validateAutoReload({
        ...DEFAULT_AUTO_RELOAD,
        minimumBalanceCents: 1_000,
        targetBalanceCents: 1_049,
      })
    ).toBe(
      'Target balance must be greater than minimum balance by at least $0.50.'
    );
    expect(
      validateAutoReload({
        ...DEFAULT_AUTO_RELOAD,
        minimumBalanceCents: 1_000,
        targetBalanceCents: 1_050,
      })
    ).toBeUndefined();
  });

  it('caps the target balance at $5,000', () => {
    expect(
      validateAutoReload({
        ...DEFAULT_AUTO_RELOAD,
        targetBalanceCents: 500_001,
      })
    ).toBe('Target balance can be at most $5,000.');
    expect(
      validateAutoReload({
        ...DEFAULT_AUTO_RELOAD,
        targetBalanceCents: 500_000,
      })
    ).toBeUndefined();
  });

  it('requires a monthly spend limit of at least $5 when one is set', () => {
    expect(
      validateAutoReload({
        ...DEFAULT_AUTO_RELOAD,
        monthlySpendLimitCents: 499,
      })
    ).toBe('Monthly spend limit must be at least $5, or leave it blank.');
    expect(
      validateAutoReload({
        ...DEFAULT_AUTO_RELOAD,
        monthlySpendLimitCents: 500,
      })
    ).toBeUndefined();
    expect(
      validateAutoReload({
        ...DEFAULT_AUTO_RELOAD,
        monthlySpendLimitCents: null,
      })
    ).toBeUndefined();
  });
});

describe('usage shares', () => {
  it('rounds to whole percents without hiding small shares', () => {
    expect(describeShare({ percentOfUsage: 30.4, percentOfLimit: 12.6 })).toBe(
      '30% of usage · 13% of limit'
    );
    expect(describeShare({ percentOfUsage: 0.2, percentOfLimit: 0 })).toBe(
      '<1% of usage · 0% of limit'
    );
    expect(describeShare({ percentOfUsage: 100, percentOfLimit: null })).toBe(
      '100% of usage'
    );
  });
});
