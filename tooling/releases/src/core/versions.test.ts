import { describe, expect, test } from 'bun:test';
import { ManifestValidationError } from './types.ts';
import { calVer, desktopIdentity, isNewer } from './versions.ts';

describe('desktop release versions', () => {
  test('preserve native build numbers used in signed package metadata', () => {
    expect(desktopIdentity('refs/tags/v2026.01.02.3')).toEqual({
      tag: 'v2026.01.02.3',
      version: '2026.102.3',
      nativeBuild: 202601020003,
    });
    expect(desktopIdentity('v1.0.42')).toEqual({
      tag: 'v1.0.42',
      version: '1.0.42',
      nativeBuild: 100000042,
    });
  });

  test.each([
    'v2025.2.29.1',
    'v0001.1.1.1',
    'v1.01.2',
    'v0.0.0',
    'v10000.1.1',
    'v1.2.3-rc.1',
  ])('rejects an invalid desktop tag %s', (tag) =>
    expect(() => desktopIdentity(tag)).toThrow(ManifestValidationError));

  test('sorts day and revision numerically, with equality distinct from newer', () => {
    expect(isNewer('2026.102.10', '2026.102.2')).toBe(true);
    expect(isNewer('2026.101.99', '2026.102.0')).toBe(false);
    expect(isNewer('2026.102.2', '2026.102.2')).toBe(false);
  });
});

describe('calendar release versions', () => {
  test('preserves valid dates and revision bounds', () => {
    expect(calVer('v2024.02.29', 'macrod')).toBe('2024.229.0');
    expect(calVer('v2026.1.2.65535', 'macrod')).toBe('2026.102.65535');
    expect(calVer('v2026.01.02.99', 'android')).toBe('2026.102.99');
    expect(
      isNewer(
        calVer('v2026.1.2.10', 'macrod'),
        calVer('v2026.01.02.9', 'macrod')
      )
    ).toBe(true);
    expect(
      isNewer(calVer('v2026.1.2', 'android'), calVer('v2026.1.2.0', 'android'))
    ).toBe(false);
  });

  test('rejects invalid dates and product-specific build bounds', () => {
    expect(() => calVer('v2026.2.29', 'macrod')).toThrow(
      ManifestValidationError
    );
    expect(() => calVer('v2026.4.31', 'android')).toThrow(
      ManifestValidationError
    );
    expect(() => calVer('v2026.1.2.65536', 'macrod')).toThrow(
      ManifestValidationError
    );
    expect(() => calVer('v2026.1.2.100', 'android')).toThrow(
      ManifestValidationError
    );
    expect(() => calVer('v1999.1.2', 'android')).toThrow(
      ManifestValidationError
    );
  });
});
