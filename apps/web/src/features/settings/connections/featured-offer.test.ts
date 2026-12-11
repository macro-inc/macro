import type { CatalogApp } from '@queries/connectors';
import { describe, expect, it } from 'vitest';
import { featuredOffer } from './featured-offer';

function entry(overrides: Partial<CatalogApp> = {}): CatalogApp {
  return {
    key: 'app/github',
    slug: 'github',
    name: 'GitHub',
    categories: [],
    products: [],
    availability: 'available',
    source: 'macro',
    ...overrides,
  };
}

describe('a featured app’s offer from the catalog', () => {
  it('offers Connect and knows nothing until the catalog loads', () => {
    expect(featuredOffer({ loaded: false, entry: undefined })).toEqual({
      connectable: true,
      notices: [],
    });
  });

  it('takes its provider from the entry, with no notice when healthy', () => {
    expect(featuredOffer({ loaded: true, entry: entry() })).toEqual({
      connectable: true,
      statusLabel: undefined,
      notices: [],
      source: 'macro',
    });
  });

  it('shows an outage and stays connectable', () => {
    const offer = featuredOffer({
      loaded: true,
      entry: entry({ notices: [{ kind: 'outage' }] }),
    });
    expect(offer.connectable).toBe(true);
    expect(offer.notices).toEqual([{ kind: 'outage', message: undefined }]);
  });

  it('can’t be connected when the entry is unavailable, with its copy', () => {
    const offer = featuredOffer({
      loaded: true,
      entry: entry({ availability: 'unavailable' }),
    });
    expect(offer).toMatchObject({
      connectable: false,
      statusLabel: 'Unavailable',
      notices: [{ kind: 'unavailable' }],
      source: 'macro',
    });
  });

  it('is temporarily unavailable when the server says an outage stops it', () => {
    const down = entry({
      availability: 'unavailable',
      notices: [{ kind: 'outage' }],
    });
    expect(featuredOffer({ loaded: true, entry: down })).toMatchObject({
      connectable: false,
      statusLabel: 'Temporarily unavailable',
    });
  });

  it('can’t be connected, and has no provider, when the catalog has no entry', () => {
    expect(featuredOffer({ loaded: true, entry: undefined })).toEqual({
      connectable: false,
      statusLabel: 'Unavailable',
      notices: [{ kind: 'unavailable' }],
    });
  });
});
