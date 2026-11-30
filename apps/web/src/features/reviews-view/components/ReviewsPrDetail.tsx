import { useAnalytics } from '@app/lib/analytics/analytics-context';
import {
  createSearchParams,
  useNavigate,
  useRouteParams,
} from '@app/lib/split-router';
import { reviewsPrRoute, reviewsSplitRoute } from '@app/routes/routes';
import { PrPage } from '@block-pr/pr-page';
import { fireAndForget } from '@core/util/fireAndForget';
import { onMount } from 'solid-js';
import { reviewsTabSearch, reviewsTabSearchCodec } from '../reviews-tab-search';

export function ReviewsPrDetail(props: { foreignEntityId: string }) {
  const analytics = useAnalytics();
  const navigate = useNavigate();
  const [tab] = createSearchParams(reviewsTabSearch);
  const returnToList = () =>
    fireAndForget(
      navigate(
        { route: reviewsSplitRoute, params: {} },
        {
          replace: true,
          search: {
            [reviewsTabSearch.namespace]: reviewsTabSearchCodec.serialize({
              tab: tab.tab,
            }),
          },
        }
      ),
      'pr-back-to-reviews'
    );
  onMount(() => {
    analytics.pageView('pr');
    analytics.track('open_entity', {
      entityType: 'pr',
      entityId: props.foreignEntityId,
    });
  });
  return (
    <PrPage
      foreignEntityId={props.foreignEntityId}
      hosted
      onBack={returnToList}
    />
  );
}

export function ReviewsPrDetailRouteView() {
  const params = useRouteParams(reviewsPrRoute);
  return <ReviewsPrDetail foreignEntityId={params.foreignEntityId} />;
}
