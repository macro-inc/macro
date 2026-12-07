import { EmailThreadLabelsDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { type Accessor, createMemo } from 'solid-js';
import { createLiveQuery } from '../../graphql-cache/solid/create-live-query';
import { isShownLabel, shownLabelsOf, useEmailLabelNames } from './label-names';

/**
 * One thread's labels as its reader may see them: the server leaves out labels
 * made in inboxes the reader doesn't own or manage. Display readers use the
 * cached thread; the label manager can fetch a missing thread. Never suspends.
 */
export function useEmailThreadLabelsQuery(
  threadId: Accessor<string>,
  fetchMissing = false
) {
  return createLiveQuery(
    EmailThreadLabelsDocument,
    () => ({ threadId: threadId() }),
    () => ({
      enabled: threadId().length > 0,
      client: getGraphqlSoupClient(),
      requestPolicy: fetchMissing
        ? ('cache-first' as const)
        : ('cache-only' as const),
      select: (data) => data.user.emailThread?.labels ?? [],
    })
  );
}

/**
 * The labels an open thread shows, named as in its inbox: the ones people
 * made that Gmail doesn't hide from the message list.
 */
export function useShownThreadLabels(threadId: Accessor<string>) {
  const labels = useEmailThreadLabelsQuery(threadId);
  const names = useEmailLabelNames(() =>
    (labels.data ?? []).some(isShownLabel)
  );
  return createMemo(() => shownLabelsOf(labels.data ?? [], names()));
}
