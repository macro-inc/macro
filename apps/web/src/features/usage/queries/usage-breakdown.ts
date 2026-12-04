import type { UsageBreakdown as WireUsageBreakdown } from '@service-auth/generated/schemas/usageBreakdown';
import type { UsageBreakdown } from '../core/usage';

/** The auth service's usage breakdown in the feature's vocabulary. */
export function toUsageBreakdown(wire: WireUsageBreakdown): UsageBreakdown {
  return {
    periodStart: wire.periodStart,
    periodEnd: wire.periodEnd,
    categories: wire.categories.map((category) => ({
      category: category.category,
      percentOfUsage: category.percentOfUsage,
      percentOfLimit: category.percentOfLimit ?? null,
      top: category.top.map((entry) => ({
        source: { kind: entry.source.type, id: entry.source.id },
        percentOfUsage: entry.percentOfUsage,
        percentOfLimit: entry.percentOfLimit ?? null,
      })),
    })),
  };
}
