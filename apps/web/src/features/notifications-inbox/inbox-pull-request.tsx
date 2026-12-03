import { PrTimeline } from '@block-pr/component/PrTimeline';
import {
  PrDescription,
  PrMetadata,
  usePrDetail,
} from '@block-pr/views/PrDetail';
import { Show, Suspense } from 'solid-js';
import type { FeedPullRequestProps } from './context/notifications-feed-host';

/**
 * A pull request on a card of the Notifications feed, under the card's own
 * title: its status, author, size and labels, as the PR's page shows them, and
 * once `expanded`, its description and timeline too. It marks nothing read: the
 * reader expanding the card works in it, which marks the row seen.
 */
export function InboxPullRequest(props: FeedPullRequestProps) {
  const detail = usePrDetail(() => props.foreignEntityId);
  return (
    <Show when={detail.data()}>
      {(data) => (
        <div class="flex min-w-0 flex-col gap-4">
          <PrMetadata
            class="mb-0"
            prRef={data().prRef}
            pullRequest={data().pullRequest}
          />
          <Show when={props.expanded}>
            <PrDescription pullRequest={data().pullRequest} />
            <Suspense>
              <PrTimeline
                githubItems={data().pullRequest.comments ?? []}
                source={detail.discussionSource}
              />
            </Suspense>
          </Show>
        </div>
      )}
    </Show>
  );
}
