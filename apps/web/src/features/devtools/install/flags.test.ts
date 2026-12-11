import { createLocalClient } from '@app/lib/devtools';
import { afterEach, expect, it, vi } from 'vitest';
import { flagsSnapshotSchema } from '../core/flags';
import install from './flags';

// Records each read that PostHog would count as an exposure of the flag.
const exposures = vi.hoisted((): string[] => []);
vi.mock('@app/lib/analytics', () => ({
  analytics: {
    posthog: {
      isFeatureEnabled: (key: string, options?: { send_event?: boolean }) => {
        if (options?.send_event !== false) exposures.push(key);
        return true;
      },
      onFeatureFlags: () => () => {},
      getFeatureFlagPayload: () => undefined,
    },
  },
}));

const stored = () =>
  JSON.parse(localStorage.getItem('macro:devtools:flag-overrides') ?? 'null');

afterEach(() => localStorage.clear());

it('stores overrides where defineFlag reads them, and reports them as not applied', async () => {
  const uninstall = install();
  const client = createLocalClient();
  const act = (action: string, id: string, value: boolean | null) =>
    client.act('flags', action, { id, value });

  await act('setOverride', 'enable-gantt', false);
  await act('setOverride', 'ENABLE_PDF_TABS', false);
  expect(stored()).toEqual({ 'enable-gantt': false, ENABLE_PDF_TABS: false });

  const { flags } = flagsSnapshotSchema.parse(await client.snapshot('flags'));
  expect(flags.find((flag) => flag.id === 'ENABLE_PDF_TABS')).toEqual({
    id: 'ENABLE_PDF_TABS',
    kind: 'env',
    value: true,
    origin: 'default',
    stored: false,
    overridable: true,
  });
  expect(flags.find((flag) => flag.id === 'enable-gantt')).toMatchObject({
    posthog: true,
    stored: false,
  });
  expect(exposures).toEqual([]);

  await act('setOverride', 'enable-gantt', null);
  expect(stored()).toEqual({ ENABLE_PDF_TABS: false });
  await expect(act('setOverride', 'enable-devtools', true)).rejects.toThrow(
    'takes no local override'
  );
  await expect(act('setOverride', 'no-such-flag', true)).rejects.toThrow();

  await client.act('flags', 'clearOverrides');
  expect(stored()).toBeNull();
  uninstall();
});
