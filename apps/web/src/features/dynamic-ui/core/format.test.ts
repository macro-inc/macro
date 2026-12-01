import { describe, expect, it } from 'vitest';
import { axisFormatter, formatNumber, formatValue } from './format';

describe('formatNumber', () => {
  it('writes money, shares and units as their format says', () => {
    expect(formatNumber(1284, { style: 'currency', currency: 'USD' })).toBe(
      '$1,284.00'
    );
    expect(
      formatNumber(1284.5, { style: 'currency', currency: 'USD', decimals: 0 })
    ).toBe('$1,285');
    expect(formatNumber(0.25, { style: 'percent' })).toBe('25%');
    expect(formatNumber(0.1234, { style: 'percent', decimals: 1 })).toBe(
      '12.3%'
    );
    expect(formatNumber(12, { style: 'number', unit: 'hrs' })).toBe('12 hrs');
  });

  it('signs a change and shortens a large number when asked', () => {
    expect(formatNumber(0.04, { style: 'percent' }, { signed: true })).toBe(
      '+4%'
    );
    expect(formatNumber(12_900, undefined, { compact: true })).toBe('12.9K');
  });

  it('keeps an unknown currency readable', () => {
    expect(formatNumber(5, { style: 'currency', currency: 'nope' })).toBe(
      '5 nope'
    );
  });
});

describe('formatValue', () => {
  it('passes text through and marks a missing value', () => {
    expect(formatValue('Ready', { style: 'percent' })).toBe('Ready');
    expect(formatValue(null)).toBe('—');
  });
});

describe('axisFormatter', () => {
  it('drops cents and shortens large axes', () => {
    const money = axisFormatter([12_000, 48_000], {
      style: 'currency',
      currency: 'USD',
      decimals: 2,
    });
    expect(money(20_000)).toBe('$20K');
    const small = axisFormatter([12, 48], { style: 'currency' });
    expect(small(20)).toBe('$20');
  });

  it('gives ticks the digits that tell them apart', () => {
    const millions = axisFormatter([1_318_400, 250_000], {
      style: 'currency',
      currency: 'USD',
    });
    expect([1_000_000, 1_200_000, 1_400_000].map(millions)).toEqual([
      '$1M',
      '$1.2M',
      '$1.4M',
    ]);
    const share = axisFormatter([0.012, 0.031], { style: 'percent' });
    expect(new Set([0.01, 0.015, 0.02].map(share)).size).toBe(3);
  });
});
