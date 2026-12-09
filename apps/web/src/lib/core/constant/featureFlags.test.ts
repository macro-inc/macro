import { afterEach, describe, expect, it, vi } from 'vitest';

// PostHog answers "on" for every key, so a test can tell its answer from an
// override that says "off".
vi.mock('@app/lib/analytics', () => ({
  analytics: { posthog: { isFeatureEnabled: () => true } },
}));

const STORAGE_KEY = 'macro:devtools:flag-overrides';

/** Loads the flags module as a page load does, with `stored` in localStorage. */
async function loadFlags(stored?: string) {
  if (stored !== undefined) localStorage.setItem(STORAGE_KEY, stored);
  vi.resetModules();
  return await import('./featureFlags');
}

afterEach(() => {
  localStorage.clear();
  vi.unstubAllEnvs();
});

describe('local flag overrides', () => {
  it('beat env and default, on a remote and on an env-only flag', async () => {
    vi.stubEnv('VITE_TEST_ON', 'false');
    vi.stubEnv('VITE_TEST_OFF', 'true');
    const flags = await loadFlags(
      '{"test-on":true,"test-off":false,"TEST_ON":true,"TEST_OFF":false}'
    );

    const remoteOn = flags.defineFlag({
      key: 'test-on',
      env: 'TEST_ON',
      default: false,
    });
    const remoteOff = flags.defineFlag({
      key: 'test-off',
      env: 'TEST_OFF',
      default: true,
    });
    const envOn = flags.defineFlag({ env: 'TEST_ON', default: false });
    const envOff = flags.defineFlag({ env: 'TEST_OFF', default: true });

    expect(flags.isFeatureEnabled(remoteOn)).toBe(true);
    expect(flags.featureFlagAnswer(remoteOn)).toBe(true);
    expect(flags.isFeatureEnabled(remoteOff)).toBe(false);
    expect(envOn.enabled).toBe(true);
    expect(envOff.enabled).toBe(false);
    expect(flags.listFlags().slice(-3)).toEqual([
      {
        id: 'test-off',
        kind: 'remote',
        key: 'test-off',
        env: 'TEST_OFF',
        default: true,
        envOverride: true,
        localOverride: false,
        overridable: true,
      },
      expect.objectContaining({ id: 'TEST_ON', kind: 'env' }),
      expect.objectContaining({ id: 'TEST_OFF', localOverride: false }),
    ]);
  });

  it('leave a flag they do not name to env, then default, then PostHog', async () => {
    vi.stubEnv('VITE_TEST_ENV', 'false');
    const flags = await loadFlags('{"another-flag":true}');

    const byEnv = flags.defineFlag({
      key: 'test-env',
      env: 'TEST_ENV',
      default: true,
    });
    const byDefault = flags.defineFlag({ key: 'test-default', default: false });
    const byPosthog = flags.defineFlag({ key: 'test-posthog' });

    expect(flags.isFeatureEnabled(byEnv)).toBe(false);
    expect(flags.isFeatureEnabled(byDefault)).toBe(false);
    expect(flags.isFeatureEnabled(byPosthog)).toBe(true);
  });

  it('do not reach a flag that is not overridable', async () => {
    const flags = await loadFlags('{"test-gate":true,"enable-devtools":true}');

    const gate = flags.defineFlag({
      key: 'test-gate',
      default: false,
      overridable: false,
    });

    expect(gate.override).toBe(false);
    // The flag that gates devtools is one of them.
    expect(flags.enableDevtools.override).not.toBe(true);
    expect(
      flags.listFlags().find((flag) => flag.id === 'enable-devtools')
    ).toMatchObject({ localOverride: undefined, overridable: false });
  });

  it.each([
    ['text that is not JSON', 'on'],
    ['a value that is not a boolean', '{"test-flag":"true","TEST_FLAG":true}'],
    ['a list', '[true]'],
    ['null', 'null'],
  ])('are ignored when the stored value is %s', async (_, stored) => {
    const flags = await loadFlags(stored);

    const remote = flags.defineFlag({ key: 'test-flag', default: false });
    const envOnly = flags.defineFlag({ env: 'TEST_FLAG', default: false });

    expect(flags.readStoredFlagOverrides()).toEqual({});
    expect(flags.isFeatureEnabled(remote)).toBe(false);
    expect(envOnly.enabled).toBe(false);
  });
});

describe('listFlags', () => {
  it('has each defined flag once, by its key or its env name', async () => {
    const flags = await loadFlags();
    const ids = flags.listFlags().map((flag) => flag.id);

    expect(ids).toContain('enable-devtools');
    expect(ids).toContain('ENABLE_PDF_TABS');
    expect(ids.filter((id, index) => ids.indexOf(id) !== index)).toEqual([]);
  });
});
