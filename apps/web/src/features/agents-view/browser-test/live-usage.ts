import { setAiBillingSummary } from '@queries/auth/ai-billing';
import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import {
  AiUsageUpdatesDocument,
  type AiUsageUpdatesSubscription,
} from '@service-storage/graphql/generated/graphql';
import { createGraphqlSoupSubscriptionsLifecycle } from '@service-storage/graphql-soup-websocket';
import type { Client, OperationResult } from '@urql/core';
import { make, never } from 'wonka';

/**
 * A team's usage as a scripted server holds it: each seat's own usage and
 * the credits they share.
 */
export type TeamUsage = { used: Record<string, number>; credits: number };

declare global {
  interface Window {
    /** Change the team's usage on the scripted server, which pushes every
     * signed-in page its own position. */
    __aiUsageServer?: (usage: TeamUsage) => void;
  }
}

const CHANNEL = 'ai-usage-fixture-server';
const INCLUDED_CENTS = 1_000;

/** `user`'s own position in `team`, as the server would compute it. */
function position(user: string, team: TeamUsage): AiUsageSnapshot {
  const used = team.used[user] ?? 0;
  const remaining = Math.max(0, INCLUDED_CENTS - used) + team.credits;
  return {
    tier: 'premium',
    unlimited: false,
    payer: 'macro|owner@fixture',
    can_manage_billing: user === 'owner',
    seats: Object.keys(team.used).length,
    period_start: '2026-12-01T00:00:00Z',
    period_end: '2027-01-01T12:00:00Z',
    included_cents: INCLUDED_CENTS,
    used_cents: used,
    credits_consumed_cents: 0,
    credit_balance_cents: team.credits,
    credits_shared_with_team: true,
    overage_enabled: false,
    overage_limit_cents: 0,
    overage_charged_cents: 0,
    overage_suspended: false,
    uncovered_cents: 0,
    remaining_cents: remaining,
    ...(remaining <= 0 ? { blocked_reason: 'allowance_exhausted' } : {}),
  };
}

/**
 * Signs this page in as `user` on a scripted server and starts the app's own
 * realtime subscriptions over it, so pushed AI usage reaches the composer
 * through the same handler and query cache the app uses. Every page of the
 * fixture hears every change (a BroadcastChannel stands in for the server's
 * fan-out) and receives only its own position.
 */
export function startLiveUsage(user: string) {
  const changes = new BroadcastChannel(CHANNEL);
  const aiUsage = make<OperationResult<AiUsageUpdatesSubscription>>(
    (observer) => {
      const deliver = (event: MessageEvent<TeamUsage>) => {
        observer.next({
          data: {
            aiUsageUpdates: {
              snapshot: position(user, event.data),
              traceparent: null,
            },
          },
        } as OperationResult<AiUsageUpdatesSubscription>);
      };
      changes.addEventListener('message', deliver);
      return () => changes.removeEventListener('message', deliver);
    }
  );
  // Only AI usage is pushed; the app's other live subscriptions stay quiet.
  const subscription = (document: unknown) =>
    document === AiUsageUpdatesDocument ? aiUsage : never;
  // Stands in for urql's client: the lifecycle only subscribes.
  const client: Pick<Client, 'subscription' | 'query'> = {
    subscription: subscription as never,
    query: subscription as never,
  };
  const lifecycle = createGraphqlSoupSubscriptionsLifecycle({
    aiUsage: { apply: setAiBillingSummary, resync: async () => {} },
  });
  lifecycle.replace(client);

  const publish = new BroadcastChannel(CHANNEL);
  window.__aiUsageServer = (team) => {
    publish.postMessage(team);
  };
}
