import { analytics } from '@app/lib/analytics';
import { registerDevtoolsSource } from '@app/lib/devtools';
import { reloadApp } from '@app/observability/reload';
import {
  FLAG_OVERRIDES_STORAGE_KEY,
  listFlags,
  readStoredFlagOverrides,
} from '@core/constant/featureFlags';
import { z } from 'zod';
import { flagRow } from '../core/flags';

const setOverrideArgs = z.object({
  id: z.string(),
  /** `null` removes the override. */
  value: z.boolean().nullable(),
});

/**
 * The `flags` source: every defined flag, and the local overrides. An
 * override is only stored here; `defineFlag` reads it at the next page load.
 */
export default function install(): () => void {
  return registerDevtoolsSource({
    id: 'flags',
    title: 'Flags',

    snapshot() {
      const stored = readStoredFlagOverrides();
      const flags = listFlags().map((entry) => {
        // Not an exposure: listing a flag must not count the user in its
        // experiment.
        const posthog =
          entry.key === undefined
            ? undefined
            : analytics.posthog.isFeatureEnabled(entry.key, {
                send_event: false,
              });
        return flagRow(entry, posthog, stored);
      });
      return { flags };
    },

    actions: {
      setOverride(args) {
        const { id, value } = setOverrideArgs.parse(args);
        const flag = listFlags().find((entry) => entry.id === id);
        if (!flag?.overridable)
          throw new Error(`The flag "${id}" takes no local override.`);

        const { [id]: _, ...overrides } = readStoredFlagOverrides();
        if (value !== null) overrides[id] = value;
        localStorage.setItem(
          FLAG_OVERRIDES_STORAGE_KEY,
          JSON.stringify(overrides)
        );
        return null;
      },

      clearOverrides() {
        localStorage.removeItem(FLAG_OVERRIDES_STORAGE_KEY);
        return null;
      },

      reload() {
        reloadApp('user_recovery');
        return null;
      },
    },
  });
}
