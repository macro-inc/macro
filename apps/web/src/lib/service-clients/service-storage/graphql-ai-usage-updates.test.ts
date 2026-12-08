import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import {
  CombinedError,
  createRequest,
  makeOperation,
  type OperationResult,
} from '@urql/core';
import { afterEach, describe, expect, it } from 'vitest';
import { setAiBillingSummary } from '../../queries/auth/ai-billing';
import { authKeys } from '../../queries/auth/keys';
import { queryClient } from '../../queries/client';
import {
  ActivityUpdatesDocument,
  AiUsageUpdatesDocument,
  type AiUsageUpdatesSubscription,
} from './graphql/generated/graphql';
import {
  type AiUsageSummaryCache,
  createAiUsageUpdatesHandler,
  isAiUsageUpdatesSubscription,
} from './graphql-ai-usage-updates';

function snapshot(usedCents: number): AiUsageSnapshot {
  return {
    tier: 'premium',
    unlimited: false,
    payer: 'macro|owner@example.com',
    can_manage_billing: false,
    seats: 2,
    period_start: '2026-12-01T00:00:00Z',
    period_end: '2027-01-01T00:00:00Z',
    included_cents: 2_000,
    used_cents: usedCents,
    credits_consumed_cents: 0,
    credit_balance_cents: 0,
    overage_enabled: false,
    overage_limit_cents: 0,
    overage_charged_cents: 0,
    overage_suspended: false,
    uncovered_cents: 0,
    remaining_cents: 2_000 - usedCents,
  };
}

function push(
  pushed: unknown,
  traceparent: string | null = null
): OperationResult<AiUsageUpdatesSubscription> {
  return {
    data: { aiUsageUpdates: { snapshot: pushed, traceparent } },
  } as OperationResult<AiUsageUpdatesSubscription>;
}

/** A summary cache that records what reaches it and says when it did. */
function fakeSummary() {
  const applied: AiUsageSnapshot[] = [];
  let resyncs = 0;
  let lastResync: Promise<void> = Promise.resolve();
  let next = Promise.withResolvers<void>();
  let finishResync = Promise.withResolvers<void>();
  const cache: AiUsageSummaryCache = {
    async apply(value) {
      applied.push(value);
      next.resolve();
    },
    resync() {
      resyncs += 1;
      lastResync = finishResync.promise;
      return lastResync;
    },
  };
  return {
    cache,
    applied,
    resyncs: () => resyncs,
    lastResync: () => lastResync,
    nextApply: () => next.promise,
    resetApply: () => {
      next = Promise.withResolvers<void>();
    },
    finishResync: () => {
      finishResync.resolve();
      finishResync = Promise.withResolvers<void>();
    },
  };
}

afterEach(() => {
  queryClient.removeQueries({ queryKey: authKeys.aiBillingSummary.queryKey });
});

describe('AI usage pushes', () => {
  it('recognizes only the AI usage subscription', () => {
    const operation = (query: Parameters<typeof createRequest>[0]) =>
      makeOperation('subscription', createRequest(query, {}), {
        url: 'https://example.com',
        requestPolicy: 'network-only',
      });
    expect(
      isAiUsageUpdatesSubscription(operation(AiUsageUpdatesDocument))
    ).toBe(true);
    expect(
      isAiUsageUpdatesSubscription(operation(ActivityUpdatesDocument))
    ).toBe(false);
  });

  it('writes each pushed position over the summary', async () => {
    const summary = fakeSummary();
    const handler = createAiUsageUpdatesHandler(summary.cache);
    handler.onResult(
      push(
        snapshot(700),
        '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01'
      )
    );
    await summary.nextApply();
    summary.resetApply();
    handler.onResult(push(snapshot(1_900)));
    await summary.nextApply();
    expect(summary.applied.map((value) => value.used_cents)).toEqual([
      700, 1_900,
    ]);
  });

  it('ignores errors, malformed positions and pushes after disposal', async () => {
    const summary = fakeSummary();
    const handler = createAiUsageUpdatesHandler(summary.cache);
    handler.onResult({
      ...push(snapshot(10)),
      error: new CombinedError({ networkError: new Error('closed') }),
    });
    handler.onResult(push({ used_cents: 'lots' }));
    handler.dispose();
    handler.onResult(push(snapshot(20)));
    expect(summary.applied).toEqual([]);
  });

  it('reads the summary again once per break, however often it is told', async () => {
    const summary = fakeSummary();
    const handler = createAiUsageUpdatesHandler(summary.cache);
    handler.reconnect();
    handler.reconnect();
    expect(summary.resyncs()).toBe(1);
    const settled = summary.lastResync();
    summary.finishResync();
    await settled;
    handler.reconnect();
    expect(summary.resyncs()).toBe(2);
    handler.dispose();
    handler.reconnect();
    expect(summary.resyncs()).toBe(2);
  });

  it('replaces the summary query data the meter reads', async () => {
    queryClient.setQueryData(authKeys.aiBillingSummary.queryKey, snapshot(100));
    await setAiBillingSummary(snapshot(1_500));
    expect(
      queryClient.getQueryData<AiUsageSnapshot>(
        authKeys.aiBillingSummary.queryKey
      )?.used_cents
    ).toBe(1_500);
  });
});
