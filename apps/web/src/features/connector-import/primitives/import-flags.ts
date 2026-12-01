import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { type FlagOn, IMPORT_CATEGORIES } from '../core/catalog';

/**
 * The import catalog's rollout flags as PostHog reports them, reactively: a
 * row appears or leaves as soon as its flag changes, without a remount. Call
 * it in a component's setup; a flag still loading reads off.
 */
export function useImportFlags(): FlagOn {
  const flags = new Map<string, () => boolean>();
  for (const category of Object.values(IMPORT_CATEGORIES)) {
    for (const provider of category.providers) {
      if (provider.flag && !flags.has(provider.flag.key)) {
        const flag = useFeatureFlag(provider.flag);
        flags.set(provider.flag.key, () => flag().enabled);
      }
    }
  }
  return (flag) => flags.get(flag.key)?.() ?? false;
}
