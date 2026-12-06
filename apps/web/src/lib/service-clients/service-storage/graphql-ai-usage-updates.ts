import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import type { AiUsageSnapshot } from '@service-auth/ai-billing-types';
import type { Operation, OperationResult } from '@urql/core';
import { Kind } from 'graphql';
import { z } from 'zod';
import type { AiUsageUpdatesSubscription } from './graphql/generated/graphql';

/** The usage summary this page holds: the one the AI usage meter reads. */
export type AiUsageSummaryCache = {
  /** Replace it with a pushed position. */
  apply(snapshot: AiUsageSnapshot): Promise<void>;
  /** Read it again: pushes may have been missed. */
  resync(): Promise<void>;
};

/** What a push must hold for the meter to read it; the rest passes as sent. */
const PUSHED_SNAPSHOT = z
  .object({
    tier: z.string(),
    unlimited: z.boolean(),
    payer: z.string(),
    period_start: z.string(),
    period_end: z.string(),
    included_cents: z.number(),
    used_cents: z.number(),
    remaining_cents: z.number(),
  })
  .passthrough();

/** A pushed position the meter can read; a malformed one is reported. */
function isUsageSnapshot(value: unknown): value is AiUsageSnapshot {
  const parsed = PUSHED_SNAPSHOT.safeParse(value);
  if (!parsed.success)
    Telemetry.error(parsed.error, { surface: 'ai-usage-push' });
  return parsed.success;
}

export function isAiUsageUpdatesSubscription(operation: Operation): boolean {
  return operation.query.definitions.some(
    (definition) =>
      definition.kind === Kind.OPERATION_DEFINITION &&
      definition.name?.value === 'AiUsageUpdates'
  );
}

/**
 * Writes each pushed AI usage position over the summary this page holds, and
 * reads the summary again once after a break in the stream, since what was
 * pushed meanwhile never arrived. The server pushes only the signed-in user's
 * own position, and only when it changed.
 */
export function createAiUsageUpdatesHandler(cache: AiUsageSummaryCache) {
  let disposed = false;
  let resyncing = false;

  const apply = (snapshot: AiUsageSnapshot) =>
    Telemetry.span('ai_usage.apply_push', async (span) => {
      span.setAttr('ai_usage.tier', snapshot.tier);
      span.setAttr('ai_usage.blocked', snapshot.blocked_reason !== undefined);
      await cache.apply(snapshot);
    });

  const resync = async () => {
    try {
      await cache.resync();
    } finally {
      resyncing = false;
    }
  };

  return {
    onResult(result: OperationResult<AiUsageUpdatesSubscription>) {
      if (disposed || result.error) return;
      const update = result.data?.aiUsageUpdates;
      if (!update) return;
      const snapshot = update.snapshot;
      if (!isUsageSnapshot(snapshot)) return;
      fireAndForget(
        update.traceparent
          ? Telemetry.remoteContext(update.traceparent).run(() =>
              apply(snapshot)
            )
          : apply(snapshot),
        'ai-usage'
      );
    },
    reconnect() {
      if (disposed || resyncing) return;
      resyncing = true;
      fireAndForget(resync(), 'ai-usage');
    },
    dispose() {
      disposed = true;
    },
  };
}
