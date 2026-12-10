import { describe, expect, it } from 'vitest';
import { catalogProductsLine } from './catalog-products';

describe('catalogProductsLine', () => {
  it('lists every product a grant reaches', () => {
    expect(catalogProductsLine({ products: ['Drive', 'Docs', 'Sheets'] })).toBe(
      'Drive, Docs, Sheets'
    );
  });

  it('says nothing for an app of one product', () => {
    expect(catalogProductsLine({ products: [] })).toBeUndefined();
    expect(catalogProductsLine({})).toBeUndefined();
    expect(catalogProductsLine(undefined)).toBeUndefined();
  });
});
