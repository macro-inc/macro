import type { UsageBreakdown as WireUsageBreakdown } from '@service-auth/generated/schemas/usageBreakdown';
import type { UsageCategory as WireUsageCategory } from '@service-auth/generated/schemas/usageCategory';
import type { UsageSource as WireUsageSource } from '@service-auth/generated/schemas/usageSource';
import { match } from 'ts-pattern';
import type { UsageBreakdown, UsageCategory, UsageSource } from '../core/usage';

/** The auth service's usage breakdown in the feature's vocabulary. A category
 * a newer server adds reads as Other; a source kind it adds isn't listed. */
export function toUsageBreakdown(wire: WireUsageBreakdown): UsageBreakdown {
  return {
    periodStart: wire.periodStart,
    periodEnd: wire.periodEnd,
    categories: wire.categories.map((category) => ({
      category: toCategory(category.category),
      percentOfUsage: category.percentOfUsage,
      percentOfLimit: category.percentOfLimit ?? null,
      top: category.top.flatMap((entry) => {
        const source = toSource(entry.source);
        return source
          ? [
              {
                source,
                percentOfUsage: entry.percentOfUsage,
                percentOfLimit: entry.percentOfLimit ?? null,
              },
            ]
          : [];
      }),
    })),
  };
}

function toCategory(category: WireUsageCategory): UsageCategory {
  return match(category)
    .with(
      'agent_teammates',
      'routines',
      'chats_and_agents',
      'documents',
      'sdk_and_api',
      'other',
      (known) => known
    )
    .exhaustive((): UsageCategory => 'other');
}

function toSource(source: WireUsageSource): UsageSource | undefined {
  return match(source)
    .with({ type: 'routine' }, ({ id }) => ({ kind: 'routine' as const, id }))
    .with({ type: 'agent_teammate' }, ({ id }) => ({
      kind: 'agent_teammate' as const,
      id,
    }))
    .with({ type: 'agent_session' }, ({ id }) => ({
      kind: 'agent_session' as const,
      id,
    }))
    .exhaustive(() => undefined);
}
