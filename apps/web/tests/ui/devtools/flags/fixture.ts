import type { FlagEntry } from '@core/constant/featureFlags';
import { flagRow } from '../../../../src/features/devtools/core/flags';
import type { DevtoolsFixture } from '../fake-client';

type FixtureFlag = Omit<FlagEntry, 'localOverride'> & { posthog?: boolean };

const remote = (key: string, flag: Partial<FixtureFlag>): FixtureFlag => ({
  id: key,
  kind: 'remote',
  key,
  default: undefined,
  envOverride: undefined,
  overridable: true,
  ...flag,
});

const FLAGS: FixtureFlag[] = [
  remote('enable-fixture-remote', { posthog: true }),
  remote('enable-fixture-forced', { posthog: true }),
  remote('enable-fixture-unanswered', {}),
  remote('enable-fixture-gate', { default: true, overridable: false }),
  {
    id: 'ENABLE_FIXTURE_ENV',
    kind: 'env',
    env: 'ENABLE_FIXTURE_ENV',
    default: true,
    envOverride: undefined,
    overridable: true,
  },
];

// The overrides the fake page loaded with, and the ones in its storage.
let loaded: Record<string, boolean> = { 'enable-fixture-forced': false };
let stored = { ...loaded };

/** The `flags` source of a page that loaded with one override. */
export default {
  id: 'flags',
  title: 'Flags',
  get snapshot() {
    return {
      flags: FLAGS.map(({ posthog, ...entry }) =>
        flagRow({ ...entry, localOverride: loaded[entry.id] }, posthog, stored)
      ),
    };
  },
  actions: {
    setOverride(args) {
      const { id, value } = args as { id: string; value: boolean | null };
      const { [id]: _, ...rest } = stored;
      stored = value === null ? rest : { ...rest, [id]: value };
      return null;
    },
    clearOverrides() {
      stored = {};
      return null;
    },
    // A reload loads the page with what is in storage.
    reload() {
      loaded = { ...stored };
      return null;
    },
  },
} satisfies DevtoolsFixture;
