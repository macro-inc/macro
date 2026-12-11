import type { PersistenceStorage } from '@app/lib/persistence';
import type { PostHog } from 'posthog-js';
import { createMemo, createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { declaredDevValue, type FlagKey } from './declared';
import { createFlagPigFlagSource } from './flagpig-source';
import { createPostHogFlagSource } from './posthog-source';
import {
  type FeatureFlagSource,
  featureFlagSourceKind,
  withDeclaredDevValues,
} from './source';

type FeatureFlagsCallback = Parameters<PostHog['onFeatureFlags']>[0];

/** posthog-js as the source sees it: answers per key and its flags callback. */
function fakePostHog(options: { started?: boolean; cached?: string[] } = {}) {
  const answers = new Map<string, boolean>();
  const exposures: string[] = [];
  let callback: FeatureFlagsCallback | undefined;
  const posthog = {
    __loaded: options.started ?? true,
    featureFlags: { getFlags: () => options.cached ?? [] },
    isFeatureEnabled: (key: string, options?: { send_event?: boolean }) => {
      if (options?.send_event !== false) exposures.push(key);
      return answers.get(key);
    },
    getFeatureFlagPayload: (key: string) =>
      key === 'pipedream-outage-banner' ? 'outage-7' : undefined,
    onFeatureFlags: (next: FeatureFlagsCallback) => {
      callback = next;
      return () => {};
    },
  };

  /** PostHog answers `flags` (or fails to answer at all). */
  const answer = (flags: Record<string, boolean>, failed = false) => {
    if (!failed) {
      answers.clear();
      for (const [key, enabled] of Object.entries(flags))
        answers.set(key, enabled);
    }
    callback?.([], {}, failed ? { errorsLoading: true } : undefined);
  };

  return { posthog, answer, exposures };
}

/** A flagPig over HTTP, with the requests the source made. */
function fakeFlagPig(initial: Record<string, boolean>) {
  const flags = new Map(Object.entries(initial));
  const requests: string[] = [];
  let reachable = true;
  const fetch = async (url: string) => {
    requests.push(url);
    if (!reachable) throw new TypeError('Failed to fetch');
    const path = new URL(url).pathname;
    if (path === '/flagpig/api/flags') {
      return Response.json({ flags: Object.fromEntries(flags) });
    }
    return Response.json({ error: 'no route' }, { status: 404 });
  };
  return {
    fetch,
    flags,
    requests,
    setReachable: (next: boolean) => (reachable = next),
  };
}

/** Resolves once the source has applied the answer `act` gives it. */
async function answered(source: FeatureFlagSource, act: () => void) {
  const applied = nextAnswer(source);
  act();
  await applied;
}

/** Resolves once the source has applied its next answer. */
function nextAnswer(source: FeatureFlagSource): Promise<void> {
  return new Promise((resolve) => {
    const unsubscribe = source.subscribe(() => {
      unsubscribe();
      resolve();
    });
  });
}

type Answer = { flags: Record<string, boolean> } | undefined;

const NO_STORAGE: PersistenceStorage<Answer> = {
  restore: () => undefined,
  write: () => {},
};

function startFlagPig(
  server: ReturnType<typeof fakeFlagPig>,
  storage: PersistenceStorage<Answer> = NO_STORAGE
) {
  let refresh!: () => void;
  const source = createFlagPigFlagSource({
    host: 'http://stack.localhost/flagpig',
    fetch: server.fetch,
    watch: (ask) => (refresh = ask),
    storage,
  });
  return { source, refresh: () => refresh() };
}

describe('feature-flag source selection', () => {
  it('reads flagPig only when the build says flagpig', () => {
    expect(featureFlagSourceKind('flagpig')).toBe('flagpig');
    expect(featureFlagSourceKind(undefined)).toBe('posthog');
    expect(featureFlagSourceKind('posthog')).toBe('posthog');
  });
});

describe('PostHog flag source', () => {
  it('is loading until PostHog answers, then follows each answer reactively', async () => {
    const { posthog, answer } = fakePostHog();
    const source = createPostHogFlagSource(posthog);
    const { enabled, dispose } = createRoot((dispose) => ({
      enabled: createMemo(() => source.read('enable-gantt')),
      dispose,
    }));

    expect(source.loaded()).toBe(false);
    expect(enabled()).toBeUndefined();

    await answered(source, () => answer({ 'enable-gantt': true }));
    expect(source.loaded()).toBe(true);
    expect(enabled()).toBe(true);

    await answered(source, () => answer({ 'enable-gantt': false }));
    expect(enabled()).toBe(false);
    dispose();
  });

  it('starts loaded from the flags PostHog cached on the last visit', () => {
    const { posthog } = fakePostHog({ cached: ['enable-gantt'] });
    expect(createPostHogFlagSource(posthog).loaded()).toBe(true);
  });

  it('answers at once, every flag off, in a build that never started PostHog', () => {
    const { posthog } = fakePostHog({ started: false });
    const source = createPostHogFlagSource(posthog);
    expect(source.loaded()).toBe(true);
    expect(source.unreachable()).toBe(true);
    expect(source.read('enable-gantt')).toBeUndefined();
  });

  it('marks an unreachable PostHog loaded and keeps its last answer', async () => {
    const { posthog, answer } = fakePostHog();
    const source = createPostHogFlagSource(posthog);

    await answered(source, () => answer({ 'enable-gantt': true }));
    await answered(source, () => answer({}, true));
    expect(source.unreachable()).toBe(true);
    expect(source.loaded()).toBe(true);
    expect(source.read('enable-gantt')).toBe(true);
  });

  it('passes payloads through', () => {
    const { posthog } = fakePostHog();
    const source = createPostHogFlagSource(posthog);
    expect(source.payload('pipedream-outage-banner')).toBe('outage-7');
  });

  it('counts an exposure for a read but not for a peek', () => {
    const { posthog, answer, exposures } = fakePostHog();
    const source = createPostHogFlagSource(posthog);
    answer({ 'enable-gantt': true });

    expect(source.peek('enable-gantt')).toBe(true);
    expect(exposures).toEqual([]);
    expect(source.read('enable-gantt')).toBe(true);
    expect(exposures).toEqual(['enable-gantt']);
  });
});

describe('flagPig flag source', () => {
  it('reads GET /api/flags and shows a flip on the next poll, without a reload', async () => {
    const server = fakeFlagPig({ 'enable-gantt': false });
    const { source, refresh } = startFlagPig(server);
    const { enabled, dispose } = createRoot((dispose) => ({
      enabled: createMemo(() => source.read('enable-gantt')),
      dispose,
    }));
    expect(source.loaded()).toBe(false);

    await nextAnswer(source);
    expect(server.requests).toEqual([
      'http://stack.localhost/flagpig/api/flags',
    ]);
    expect(source.loaded()).toBe(true);
    expect(enabled()).toBe(false);

    server.flags.set('enable-gantt', true);
    refresh();
    await nextAnswer(source);
    expect(enabled()).toBe(true);
    expect(source.payload('enable-gantt')).toBeUndefined();
    dispose();
  });

  it('reads a key flagPig does not list off, without asking flagPig about it', async () => {
    const server = fakeFlagPig({});
    const { source } = startFlagPig(server);
    await nextAnswer(source);

    expect(source.read('enable-forms')).toBe(false);
    expect(
      server.requests.filter((url) => url.includes('/api/flags/'))
    ).toHaveLength(0);
  });

  it('reads every flag off while flagPig is unreachable, and keeps a later answer through an outage', async () => {
    const server = fakeFlagPig({ 'enable-gantt': true });
    server.setReachable(false);
    const { source, refresh } = startFlagPig(server);

    await nextAnswer(source);
    expect(source.loaded()).toBe(true);
    expect(source.unreachable()).toBe(true);
    expect(source.read('enable-gantt')).toBeUndefined();

    server.setReachable(true);
    refresh();
    await nextAnswer(source);
    expect(source.read('enable-gantt')).toBe(true);

    server.setReachable(false);
    refresh();
    await nextAnswer(source);
    expect(source.unreachable()).toBe(true);
    expect(source.read('enable-gantt')).toBe(true);
  });

  it('starts from the last answer it stored, then saves the new one', async () => {
    const server = fakeFlagPig({ 'enable-gantt': false });
    const written: unknown[] = [];
    const { source } = startFlagPig(server, {
      restore: () => ({ flags: { 'enable-gantt': true } }),
      write: (answer) => written.push(answer),
    });

    expect(source.loaded()).toBe(true);
    expect(source.read('enable-gantt')).toBe(true);

    await nextAnswer(source);
    expect(source.read('enable-gantt')).toBe(false);
    expect(written).toEqual([{ flags: { 'enable-gantt': false } }]);
  });
});

describe('declared dev values', () => {
  it('answer before PostHog for the flags that declare one', () => {
    const { posthog, answer } = fakePostHog();
    const dev = (key: FlagKey) => (key === 'enable-slides' ? true : undefined);
    const source = withDeclaredDevValues(createPostHogFlagSource(posthog), dev);

    expect(source.read('enable-slides')).toBe(true);
    expect(source.read('enable-git-blame')).toBeUndefined();
    answer({ 'enable-slides': false, 'enable-git-blame': true });
    expect(source.read('enable-slides')).toBe(true);
    expect(source.peek('enable-git-blame')).toBe(true);
  });

  it('come from feature-flags.json', () => {
    expect(declaredDevValue('enable-slides')).toBe(true);
    expect(declaredDevValue('composio')).toBeUndefined();
  });
});
