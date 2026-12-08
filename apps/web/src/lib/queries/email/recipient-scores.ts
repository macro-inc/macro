import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import {
  type EmailRecipientScoreRow,
  fetchEmailRecipientScores,
} from '@service-storage/email-recipient-scores';
import { useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import { unwrap } from 'solid-js/store';
import { assertQueryAccount, type QueryAccount } from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { canonicalContactUserId } from '../contacts/contact-user-id';
import { queryReadyGate } from '../gate';
import { emailKeys } from './keys';

const RECIPIENT_SCORES_STALE_TIME = 15 * 60 * 1000;
const RECIPIENT_SCORES_LIMIT = 500;
const EMPTY_SCORES: ReadonlyMap<string, number> = new Map();

export function emailRecipientScoresQueryOptions(
  account: QueryAccount | undefined,
  enabled: boolean
) {
  return {
    queryKey: emailKeys.recipientScores(account?.userId).queryKey,
    queryFn: async ({
      signal,
    }: {
      signal: AbortSignal;
    }): Promise<EmailRecipientScoreRow[]> => {
      assertQueryAccount(account);
      signal.throwIfAborted();
      const user = await Telemetry.span(
        'email.recipient_scores.fetch',
        async (span) => {
          const result = await fetchEmailRecipientScores(
            signal,
            RECIPIENT_SCORES_LIMIT
          );
          span.setAttr(
            'email.recipient_scores.count',
            result.emailRecipientScores.length
          );
          return result;
        }
      );
      signal.throwIfAborted();
      assertQueryAccount(account);
      if (user.id && user.id !== account.userId) return [];
      return user.emailRecipientScores;
    },
    enabled: !!account && enabled,
    staleTime: RECIPIENT_SCORES_STALE_TIME,
    refetchOnWindowFocus: false,
    retryOnMount: false,
    retry: false,
  };
}

function recipientScoresForAccountOptions(
  account: QueryAccount | undefined,
  enabled: boolean
) {
  return {
    ...emailRecipientScoresQueryOptions(account, enabled),
    select: (rows: EmailRecipientScoreRow[]) => ({ account, rows }),
  };
}

/** Server-fallback parity view over the shared recipient-scores query.
 * Primary ranking flows strictly through the GraphQL cache's `PersonFacts`
 * projection (`ContactContextPublisher` -> `cache-core`). */
export function useEmailRecipientScores(
  enabled: Accessor<boolean>
): Accessor<ReadonlyMap<string, number>> {
  const account = useQueryAccount();
  const query = useQuery(() =>
    recipientScoresForAccountOptions(account(), enabled())
  );
  return createMemo(() => {
    const current = account();
    if (!enabled() || !current || !queryReadyGate(query)) return EMPTY_SCORES;
    if (
      query.data.account?.userId !== current.userId ||
      query.data.account?.session !== current.session
    )
      return EMPTY_SCORES;
    const map = new Map<string, number>();
    for (const row of unwrap(query.data).rows) {
      const id = canonicalContactUserId(row.userId);
      const ms = Math.trunc(row.frecencyMs);
      if (!id || !Number.isSafeInteger(ms) || ms <= 0) continue;
      const previous = map.get(id) ?? 0;
      if (ms > previous) map.set(id, ms);
    }
    return map;
  });
}

/** Refresh recipient correspondence scores after an email send settles so
 * newly emailed recipients rise immediately in the local people projection. */
export function invalidateEmailRecipientScores(): void {
  fireAndForget(
    queryClient.invalidateQueries({
      queryKey: emailKeys.recipientScores._def,
    }),
    'email'
  );
}
