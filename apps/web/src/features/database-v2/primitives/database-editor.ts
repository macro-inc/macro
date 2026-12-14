import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableDatabaseV2 } from '@core/constant/featureFlags';
import { type Accessor, createMemo } from 'solid-js';

/**
 * Which database editor a host shows. `loading` until the flag has an answer:
 * the host shows its skeleton then, so the old editor never flashes first.
 */
export type DatabaseEditor = 'loading' | 'old' | 'v2';

export function databaseEditorFor(flag: {
  loading: boolean;
  enabled: boolean;
}): DatabaseEditor {
  if (flag.loading) return 'loading';
  return flag.enabled ? 'v2' : 'old';
}

/** The one read of `enable-database-v2`. Every database host switches on it. */
export function useDatabaseEditor(): Accessor<DatabaseEditor> {
  const flag = useFeatureFlag(enableDatabaseV2);
  return createMemo(() => databaseEditorFor(flag()));
}
