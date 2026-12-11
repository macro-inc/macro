import { describe, expect, it } from 'vitest';
import {
  catalogAppConnectable,
  catalogLookupConnectable,
} from './availability';

const AVAILABLE = { availability: 'available' } as const;
const GONE = { availability: 'unavailable' } as const;

describe('whether a catalog app can be connected', () => {
  it('follows the availability the server computed', () => {
    expect(catalogAppConnectable(AVAILABLE)).toBe(true);
    expect(catalogAppConnectable(GONE)).toBe(false);
  });

  it('offers connecting until the catalog loads, and never for an unlisted app', () => {
    expect(catalogLookupConnectable({ loaded: false, entry: undefined })).toBe(
      true
    );
    expect(catalogLookupConnectable({ loaded: true, entry: undefined })).toBe(
      false
    );
    expect(catalogLookupConnectable({ loaded: true, entry: GONE })).toBe(false);
    expect(catalogLookupConnectable({ loaded: true, entry: AVAILABLE })).toBe(
      true
    );
  });
});
