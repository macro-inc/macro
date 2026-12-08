import { paneRoute } from '@app/routes/app-route';
import { describe, expect, it } from 'vitest';
import { reviewsHostedContent } from './reviews-hosted-content';
import { reviewsTabSearchCodec } from './reviews-tab-search';

describe('Reviews tab URL', () => {
  it.each([
    'all',
    'authored',
    'assigned',
    'involving',
    'review_requests',
  ] as const)('round-trips the %s tab', (tab) => {
    const encoded = reviewsTabSearchCodec.serialize({ tab });
    expect(reviewsTabSearchCodec.parse(encoded)).toEqual({
      value: { tab },
      valid: true,
    });
  });

  it('defaults to involving for invalid or missing tabs', () => {
    expect(reviewsTabSearchCodec.parse({})).toEqual({
      value: { tab: 'involving' },
      valid: true,
    });
    expect(reviewsTabSearchCodec.parse({ tab: ['invalid'] })).toEqual({
      value: { tab: 'involving' },
      valid: false,
    });
  });
});

describe('Reviews PR navigation', () => {
  it('preserves the selected tab in a new split', () => {
    const tab = reviewsTabSearchCodec.serialize({ tab: 'authored' });
    const content = reviewsHostedContent(
      { type: 'pr', id: 'pr-1' },
      tab ? { reviews: tab } : undefined
    );

    expect(content).toEqual({
      type: 'component',
      id: 'reviews',
      entryMetadata: {
        search: { reviews: { tab: ['authored'] } },
        route: paneRoute(
          { id: 'view-reviews', params: {} },
          { id: 'reviews-pr', params: { foreignEntityId: 'pr-1' } }
        ),
      },
    });
  });
});
