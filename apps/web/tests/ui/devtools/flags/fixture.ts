import type { FlagEntry } from '@core/constant/featureFlags';
import { flagsSnapshot } from '../../../../src/features/devtools/core/flags';
import type { DevtoolsFixture } from '../fake-client';

// A local stack's flagPig: three declared flags (their `local` values), the
// overrides it serves and the ones saved in its file.
const DECLARED: Record<string, boolean> = {
  'enable-fixture-remote': true,
  'enable-fixture-forced': true,
  'enable-fixture-off': false,
};
let live: Record<string, boolean> = { 'enable-fixture-forced': false };
let saved = { ...live };

const ENV_FLAG: FlagEntry = {
  id: 'ENABLE_FIXTURE_ENV',
  kind: 'env',
  env: 'ENABLE_FIXTURE_ENV',
  default: true,
  envOverride: undefined,
};

const same = () => JSON.stringify(live) === JSON.stringify(saved);

/** The `flags` source of a page on a local stack whose flagPig has one saved override. */
export default {
  id: 'flags',
  title: 'Flags',
  get snapshot() {
    return flagsSnapshot({
      source: 'flagpig',
      entries: [ENV_FLAG],
      answer: () => undefined,
      flagPig: {
        file: '/repo/feature-flags.json.local',
        overrides: live,
        unsaved: !same(),
        flags: Object.fromEntries(
          Object.entries(DECLARED).map(([key, local]) => [
            key,
            {
              enabled: live[key] ?? local,
              source: key in live ? 'override' : 'declared',
              local,
              ...(key in saved ? { saved: saved[key] } : {}),
            },
          ])
        ),
      },
    });
  },
  actions: {
    setOverride(args) {
      const { id, value } = args as { id: string; value: boolean | null };
      const { [id]: _, ...rest } = live;
      live = value === null ? rest : { ...rest, [id]: value };
      return null;
    },
    clearOverrides() {
      live = {};
      return null;
    },
    save() {
      saved = { ...live };
      return null;
    },
  },
} satisfies DevtoolsFixture;
