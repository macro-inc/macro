import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import type { Link, ListLinksResponse } from '@service-email/generated/schemas';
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
import { emailLinksQueryOptions } from './link';

const RECIPIENT_SCORES_STALE_TIME = 15 * 60 * 1000;
const RECIPIENT_SCORES_LIMIT = 500;
const EMPTY_SCORES: ReadonlyMap<string, number> = new Map();

/** Canonical key for the viewer's usable connected inboxes. Returns `undefined`
 * when the viewer has no usable inboxes so score queries stay disabled and
 * removed-inbox scores are discarded immediately. */
export function connectedInboxScopeKey(
  links: readonly Pick<Link, 'id' | 'removing'>[]
): string | undefined {
  const ids = links
    .filter((link) => !link.removing)
    .map((link) => link.id)
    .sort();
  return ids.length > 0 ? ids.join(',') : undefined;
}

export function emailRecipientScoresQueryOptions(
  account: QueryAccount | undefined,
  enabled: boolean,
  inboxScopeKey?: string
) {
  return {
    queryKey: emailKeys.recipientScores(account?.userId, inboxScopeKey)
      .queryKey,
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
          const result = await throwOnErr(() =>
            fetchEmailRecipientScores(signal, RECIPIENT_SCORES_LIMIT)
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

function recipientScoresLinksOptions(
  account: QueryAccount | undefined,
  enabled: boolean
) {
  return {
    ...emailLinksQueryOptions(account, enabled),
    select: (rows: ListLinksResponse) => ({ account, rows }),
  };
}

function recipientScoresForAccountOptions(
  account: QueryAccount | undefined,
  inboxScopeKey: string | undefined
) {
  return {
    ...emailRecipientScoresQueryOptions(
      account,
      inboxScopeKey !== undefined,
      inboxScopeKey
    ),
    select: (rows: EmailRecipientScoreRow[]) => ({
      account,
      inboxScopeKey,
      rows,
    }),
  };
}

/** Server-fallback parity view over the shared recipient-scores query.
 * Primary ranking flows strictly through the GraphQL cache's `PersonFacts`
 * projection (`ContactContextPublisher` -> `cache-core`). */
export function useEmailRecipientScores(
  enabled: Accessor<boolean>
): Accessor<ReadonlyMap<string, number>> {
  const account = useQueryAccount();
  const links = useQuery(() =>
    recipientScoresLinksOptions(account(), enabled())
  );
  const inboxScopeKey = createMemo(() => {
    const current = account();
    if (!enabled() || !current || !queryReadyGate(links)) return undefined;
    if (
      links.data.account?.userId !== current.userId ||
      links.data.account?.session !== current.session
    )
      return undefined;
    return connectedInboxScopeKey(unwrap(links.data).rows.links);
  });
  const query = useQuery(() =>
    recipientScoresForAccountOptions(account(), inboxScopeKey())
  );
  return createMemo(() => {
    const current = account();
    const scopeKey = inboxScopeKey();
    if (!enabled() || !current || !scopeKey || !queryReadyGate(query))
      return EMPTY_SCORES;
    if (
      query.data.account?.userId !== current.userId ||
      query.data.account?.session !== current.session ||
      query.data.inboxScopeKey !== scopeKey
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
