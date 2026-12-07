import { throwOnErr } from '@core/util/result';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { ApiLabel } from '@service-email/generated/schemas/apiLabel';
import { EmailUserLabelsDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { useQuery } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { assertQueryAccount, type QueryAccount } from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { mapGraphqlThreadError } from './graphql/thread';
import { emailKeys } from './keys';

/** Labels change rarely; a few minutes is fresh enough to name one. */
const LABELS_STALE_TIME = 5 * 60 * 1000;

/** The mailbox labels of every inbox the person has connected. */
export function emailUserLabelsQueryOptions(
  account: QueryAccount | undefined,
  enabled: boolean
) {
  return {
    queryKey: emailKeys.userLabels(account?.userId).queryKey,
    queryFn: async ({ signal }: { signal: AbortSignal }) => {
      assertQueryAccount(account);
      signal.throwIfAborted();
      const labels = await throwOnErr(async () => {
        const result = await getGraphqlSoupClient()
          .query(EmailUserLabelsDocument, {}, { requestPolicy: 'network-only' })
          .toPromise();
        if (result.error)
          return err(mapGraphqlThreadError(result.error).errors);
        const metadata = normalizedCacheResultMetadata(result);
        if (
          metadata?.source === 'live-network' &&
          (await metadata.persistence) === undefined
        ) {
          return err([
            {
              code: 'CACHE_UNAVAILABLE',
              message: 'Labels could not be prepared for editing',
            },
          ]);
        }
        if (!result.data)
          return err([
            { code: 'UNKNOWN', message: 'Label catalog returned no data' },
          ]);
        return ok({
          labels: result.data.user.emailLabels.map(
            (label): ApiLabel => ({
              id: label.id,
              linkId: label.linkId,
              providerLabelId: label.providerLabelId,
              name: label.name,
              createdAt: label.createdAt,
              type: label.type.toLowerCase() === 'user' ? 'User' : 'System',
              messageListVisibility:
                label.messageListVisibility.toLowerCase() === 'hide'
                  ? 'Hide'
                  : 'Show',
              labelListVisibility:
                label.labelListVisibility === 'label_hide'
                  ? 'LabelHide'
                  : label.labelListVisibility === 'label_show_if_unread'
                    ? 'LabelShowIfUnread'
                    : 'LabelShow',
            })
          ),
        });
      });
      signal.throwIfAborted();
      assertQueryAccount(account);
      return labels;
    },
    enabled: !!account && enabled,
    staleTime: LABELS_STALE_TIME,
  };
}

export function useEmailUserLabelsQuery(enabled: Accessor<boolean>) {
  const account = useQueryAccount();
  return useQuery(() => emailUserLabelsQueryOptions(account(), enabled()));
}
