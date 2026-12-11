import type { RemoteFlag } from '@core/constant/featureFlags';
import { lazy } from '@core/util/lazy';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { type JSX, Suspense } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const channelTags: RemoteFlag = { key: 'enable-channel-tags' };

// Pay the readers' cold module load once, at collection, not in the first test.
await import('./posthog');

/** The stack's flagPig: its flags, and whether it answers at all. */
const flagPig = {
  flags: new Map<string, boolean>(),
  reachable: true,
};

async function fakeFlagPigFetch(url: string | URL | Request) {
  if (!flagPig.reachable) throw new TypeError('Failed to fetch');
  const path = new URL(String(url)).pathname;
  if (path === '/api/flags') {
    return Response.json({ flags: Object.fromEntries(flagPig.flags) });
  }
  return Response.json({ enabled: false }, { status: 404 });
}

/**
 * The app's flag readers as a local-stack build loads them: selected by
 * `VITE_FEATURE_FLAGS_SOURCE=flagpig`, with flagPig's host from SERVER_HOSTS.
 */
async function loadFlagReaders() {
  vi.resetModules();
  vi.stubEnv('VITE_LOCAL_SERVERS', 'flagpig');
  vi.stubEnv('VITE_FEATURE_FLAGS_SOURCE', 'flagpig');
  const readers = await import('./posthog');
  const { featureFlagSource } = await import('@app/lib/feature-flags/source');
  const { FLAGPIG_REFRESH_MS } = await import(
    '@app/lib/feature-flags/flagpig-source'
  );
  const { isFeatureEnabled } = await import('@core/constant/featureFlags');

  /** Resolves once flagPig's next answer has been applied. */
  const nextAnswer = () =>
    new Promise<void>((resolve) => {
      const unsubscribe = featureFlagSource().subscribe(() => {
        unsubscribe();
        resolve();
      });
    });

  return { ...readers, isFeatureEnabled, nextAnswer, FLAGPIG_REFRESH_MS };
}

async function renderFlag(opts: { enabledWhenUnreachable?: boolean } = {}) {
  const { useFeatureFlag, ShowFeatureFlag, ...rest } = await loadFlagReaders();
  const firstAnswer = rest.nextAnswer();
  let result!: ReturnType<typeof useFeatureFlag>;
  const mount = vi.fn();
  const Probe = () => {
    mount();
    result = useFeatureFlag(channelTags, opts);
    return (
      <ShowFeatureFlag flag={channelTags}>
        <button>New label</button>
      </ShowFeatureFlag>
    );
  };
  const view = render(() => <Probe />);
  return { result: () => result(), mount, firstAnswer, ...rest, ...view };
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setInterval'] });
  vi.stubGlobal('fetch', fakeFlagPigFetch);
  localStorage.clear();
  flagPig.flags.clear();
  flagPig.reachable = true;
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
});

describe('flag readers over the local stack flagPig', () => {
  it('waits for flagPig, then shows a flip on the next poll without remounting', async () => {
    flagPig.flags.set(channelTags.key, false);
    const view = await renderFlag();
    expect(view.result()).toEqual({
      enabled: false,
      payload: undefined,
      loading: true,
    });

    await view.firstAnswer;
    expect(view.result().loading).toBe(false);
    expect(screen.queryByRole('button', { name: 'New label' })).toBeNull();

    flagPig.flags.set(channelTags.key, true);
    const flipped = view.nextAnswer();
    vi.advanceTimersByTime(view.FLAGPIG_REFRESH_MS);
    await flipped;
    expect(view.result().enabled).toBe(true);
    expect(view.isFeatureEnabled(channelTags)).toBe(true);
    expect(screen.getByRole('button', { name: 'New label' })).toBeTruthy();
    expect(view.mount).toHaveBeenCalledOnce();
  });

  it('asks flagPig again when the window regains focus', async () => {
    flagPig.flags.set(channelTags.key, false);
    const view = await renderFlag();
    await view.firstAnswer;

    flagPig.flags.set(channelTags.key, true);
    const flipped = view.nextAnswer();
    window.dispatchEvent(new Event('focus'));
    await flipped;
    expect(screen.getByRole('button', { name: 'New label' })).toBeTruthy();
  });

  it('keeps painted content while a flag-enabled lazy view loads', async () => {
    const { ShowFeatureFlag, nextAnswer } = await loadFlagReaders();
    let resolveView!: (view: { default: () => JSX.Element }) => void;
    let viewRequested!: () => void;
    const requested = new Promise<void>((r) => (viewRequested = r));
    const LazyView = lazy(
      () =>
        new Promise<{ default: () => JSX.Element }>((r) => {
          resolveView = r;
          viewRequested();
        })
    );
    flagPig.flags.set(channelTags.key, true);
    const firstAnswer = nextAnswer();
    render(() => (
      <Suspense fallback={<p>Suspense fallback</p>}>
        <ShowFeatureFlag flag={channelTags} fallback={<p>Painted</p>}>
          <LazyView />
        </ShowFeatureFlag>
      </Suspense>
    ));
    expect(screen.getByText('Painted')).toBeTruthy();

    // flagPig turned the flag on: the view loads behind the painted content.
    await requested;
    expect(screen.getByText('Painted')).toBeTruthy();
    expect(screen.queryByText('Suspense fallback')).toBeNull();

    resolveView({ default: () => <button>New label</button> });
    await firstAnswer;
    expect(
      await screen.findByRole('button', { name: 'New label' })
    ).toBeTruthy();
    expect(screen.queryByText('Painted')).toBeNull();
    expect(screen.queryByText('Suspense fallback')).toBeNull();
  });

  it('reads an unreachable flagPig as every flag off', async () => {
    flagPig.reachable = false;
    const view = await renderFlag();

    await view.firstAnswer;
    expect(view.result()).toEqual({
      enabled: false,
      payload: undefined,
      loading: false,
    });
  });

  it('lets a reader stay on while flagPig is unreachable, until it answers off', async () => {
    flagPig.reachable = false;
    const view = await renderFlag({ enabledWhenUnreachable: true });
    await view.firstAnswer;
    expect(view.result().enabled).toBe(true);

    flagPig.reachable = true;
    flagPig.flags.set(channelTags.key, false);
    const answered = view.nextAnswer();
    vi.advanceTimersByTime(view.FLAGPIG_REFRESH_MS);
    await answered;
    expect(view.result().enabled).toBe(false);

    // The earlier "off" is still what flagPig last said.
    flagPig.reachable = false;
    const failed = view.nextAnswer();
    vi.advanceTimersByTime(view.FLAGPIG_REFRESH_MS);
    await failed;
    expect(view.result().enabled).toBe(false);
    expect(view.mount).toHaveBeenCalledOnce();
  });
});
