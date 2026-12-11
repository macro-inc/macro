import { afterEach, describe, expect, it, vi } from 'vitest';

// The flag source answers "on" for `enable-gantt` only and has no answer for
// `enable-slides`, so a test can tell the source's answer from anything else.
vi.mock('@app/lib/feature-flags/source', () => ({
  featureFlagSource: () => ({
    read: (key: string) =>
      key === 'enable-slides' ? undefined : key === 'enable-gantt',
    peek: () => true,
  }),
}));

const RETIRED_KEY = 'macro:devtools:flag-overrides';

/** Loads the flags module as a page load does. */
async function loadFlags() {
  vi.resetModules();
  return await import('./featureFlags');
}

afterEach(() => {
  localStorage.clear();
  vi.unstubAllEnvs();
});

describe('remote flags', () => {
  it('read only the flag source, whatever an older build stored in the browser', async () => {
    localStorage.setItem(
      RETIRED_KEY,
      '{"enable-gantt":false,"enable-fig-viewer":true}'
    );
    const flags = await loadFlags();

    const on = flags.defineFlag({ key: 'enable-gantt' });
    const off = flags.defineFlag({ key: 'enable-fig-viewer' });
    const unanswered = flags.defineFlag({ key: 'enable-slides' });

    expect(flags.isFeatureEnabled(on)).toBe(true);
    expect(flags.isFeatureEnabled(off)).toBe(false);
    expect(flags.isFeatureEnabled(unanswered)).toBe(false);
    expect(flags.featureFlagAnswer(unanswered)).toBeUndefined();
    // The page load deleted the retired browser-only overrides.
    expect(localStorage.getItem(RETIRED_KEY)).toBeNull();
  });
});

describe('env-only flags', () => {
  it('read their env value, then their default', async () => {
    vi.stubEnv('VITE_TEST_ENV', 'false');
    const flags = await loadFlags();

    const byEnv = flags.defineFlag({ env: 'TEST_ENV', default: true });
    const byDefault = flags.defineFlag({ env: 'TEST_DEFAULT', default: true });
    const unset = flags.defineFlag({ env: 'TEST_UNSET' });

    expect(byEnv.enabled).toBe(false);
    expect(byDefault.enabled).toBe(true);
    expect(flags.isFeatureEnabled(unset)).toBe(false);
    expect(flags.listFlags().at(-3)).toEqual({
      id: 'TEST_ENV',
      kind: 'env',
      env: 'TEST_ENV',
      default: true,
      envOverride: false,
    });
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
