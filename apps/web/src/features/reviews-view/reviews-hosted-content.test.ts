import { paneRoute } from '@app/routes/app-route';
import { reviewsSplitRoute } from '@app/routes/routes';
import { createComponent, createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { ReviewsPrDetail } from './components/ReviewsPrDetail';
import { reviewsHostedContent } from './reviews-hosted-content';
import { reviewsTabSearchCodec } from './reviews-tab-search';

const callbacks = vi.hoisted(() => ({
  navigate: vi.fn(async () => {}),
  back: undefined as (() => void) | undefined,
}));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ pageView: () => {}, track: () => {} }),
}));
vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useNavigate: () => callbacks.navigate,
  createSearchParams: () => [{ tab: 'authored' }],
}));
vi.mock('@block-pr/pr-page', () => ({
  PrPage: (props: { onBack?: () => void }) => {
    callbacks.back = props.onBack;
    return null;
  },
}));

describe('Reviews PR navigation', () => {
  it('returns directly to the same Reviews list instead of tab history', () => {
    callbacks.navigate.mockClear();
    createRoot((dispose) => {
      createComponent(ReviewsPrDetail, { foreignEntityId: 'pr-1' });
      if (!callbacks.back) throw new Error('Missing return-to-list callback');
      callbacks.back();
      expect(callbacks.navigate).toHaveBeenCalledExactlyOnceWith(
        { route: reviewsSplitRoute, params: {} },
        { replace: true, search: { reviews: { tab: ['authored'] } } }
      );
      dispose();
    });
  });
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
