import { registerDevtoolsSource } from '@app/lib/devtools';
import {
  type FlagPigOverridesClient,
  flagPigOverridesClient,
} from '@app/lib/feature-flags/flagpig-overrides';
import {
  configuredFlagSourceKind,
  featureFlagSource,
} from '@app/lib/feature-flags/source';
import { type DefinedFlag, listFlags } from '@core/constant/featureFlags';
import { SERVER_HOSTS } from '@core/constant/servers';
import type { ResultAsync } from 'neverthrow';
import { z } from 'zod';
import { flagsSnapshot } from '../core/flags';

const setOverrideArgs = z.object({
  id: z.string(),
  /** `null` removes the override. */
  value: z.boolean().nullable(),
});

type FlagsSourceDeps = {
  source: 'flagpig' | 'posthog';
  /** The stack's flagPig; none in deployed builds. */
  flagPig?: FlagPigOverridesClient;
  entries: () => readonly DefinedFlag[];
  /** The source's answer for a key, without counting an exposure. */
  peek: (entry: DefinedFlag) => boolean | undefined;
};

/** Throws the flagPig failure, which the devtools client shows. */
async function unwrap<T>(result: ResultAsync<T, { message: string }>) {
  const settled = await result;
  if (settled.isErr()) throw new Error(settled.error.message);
  return settled.value;
}

/**
 * The `flags` source: every flag and where its value comes from. On a local
 * stack the remote flags are flagPig's, and its actions flip, save and clear
 * flagPig's overrides, which the web app and the services all read. Without
 * flagPig (hosted dev, production) it is read only: there are no browser-side
 * overrides.
 */
export function registerFlagsSource(deps: FlagsSourceDeps): () => void {
  const requireFlagPig = () => {
    if (!deps.flagPig) {
      throw new Error(
        'Overrides exist only on a local stack, in its flagPig (feature-flags.json.local).'
      );
    }
    return deps.flagPig;
  };

  return registerDevtoolsSource({
    id: 'flags',
    title: 'Flags',

    async snapshot() {
      const detail = deps.flagPig ? await deps.flagPig.flags() : undefined;
      return flagsSnapshot({
        source: deps.source,
        entries: deps.entries(),
        // Not an exposure: listing a flag must not count the user in its
        // experiment.
        answer: (entry) => deps.peek(entry),
        flagPig: detail?.match(
          (flags) => flags,
          (error) => ({ error: error.message })
        ),
      });
    },

    actions: {
      async setOverride(args) {
        const { id, value } = setOverrideArgs.parse(args);
        await unwrap(requireFlagPig().setOverride(id, value));
        return null;
      },

      async save() {
        await unwrap(requireFlagPig().save());
        return null;
      },

      async clearOverrides() {
        await unwrap(requireFlagPig().clear());
        return null;
      },
    },
  });
}

export default function install(): () => void {
  const source = configuredFlagSourceKind();
  const host = SERVER_HOSTS.flagpig;
  return registerFlagsSource({
    source,
    flagPig:
      source === 'flagpig' && host ? flagPigOverridesClient(host) : undefined,
    entries: listFlags,
    peek: (entry) =>
      entry.key === undefined ? undefined : featureFlagSource().peek(entry.key),
  });
}
