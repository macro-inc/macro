import { createLocalClient } from '@app/lib/devtools';
import {
  type FlagPigFlags,
  flagPigOverridesClient,
} from '@app/lib/feature-flags/flagpig-overrides';
import type { DefinedFlag } from '@core/constant/featureFlags';
import { afterEach, expect, it } from 'vitest';
import { flagsSnapshotSchema } from '../core/flags';
import { registerFlagsSource } from './flags';

const ENTRIES: DefinedFlag[] = [
  {
    id: 'enable-gantt',
    kind: 'remote',
    key: 'enable-gantt',
    default: undefined,
    envOverride: undefined,
  },
  {
    id: 'ENABLE_PDF_TABS',
    kind: 'env',
    env: 'ENABLE_PDF_TABS',
    default: true,
    envOverride: undefined,
  },
];

/**
 * A flagPig over `fetch`, with flagPig's API for two declared flags: flips
 * change the served overrides, `save` copies them to `saved`.
 */
function fakeFlagPig() {
  const declared: Record<string, boolean> = {
    'enable-gantt': false,
    'enable-slides': true,
  };
  const state = {
    live: {} as Record<string, boolean>,
    saved: {} as Record<string, boolean>,
    reachable: true,
  };
  const same = () => JSON.stringify(state.live) === JSON.stringify(state.saved);
  const overrides = () => ({
    file: '/repo/feature-flags.json.local',
    overrides: state.live,
    unsaved: !same(),
  });
  const detail = (): FlagPigFlags => ({
    ...overrides(),
    flags: Object.fromEntries(
      Object.entries(declared).map(([key, local]) => [
        key,
        {
          enabled: state.live[key] ?? local,
          source: key in state.live ? 'override' : 'declared',
          local,
          ...(key in state.saved ? { saved: state.saved[key] } : {}),
        },
      ])
    ),
  });

  const fetch = async (url: string, init: RequestInit): Promise<Response> => {
    if (!state.reachable) throw new TypeError('Failed to fetch');
    const path = new URL(url).pathname;
    const key = decodeURIComponent(path.split('/')[3] ?? '');
    const answer = (body: unknown, status = 200) =>
      new Response(JSON.stringify(body), { status });
    if (path === '/api/flags') return answer(detail());
    if (path.startsWith('/api/flags/') && !(key in declared))
      return answer({ error: `${key} is not declared` }, 404);
    if (init.method === 'PUT') {
      state.live = {
        ...state.live,
        [key]: JSON.parse(String(init.body)).enabled,
      };
      return answer({});
    }
    if (path.endsWith('/reset')) {
      const { [key]: _, ...rest } = state.live;
      state.live = rest;
      return answer({});
    }
    if (path === '/api/overrides/save') state.saved = { ...state.live };
    if (path === '/api/overrides/clear') state.live = {};
    return answer(overrides());
  };
  return { state, client: flagPigOverridesClient('http://flagpig', fetch) };
}

let uninstall = () => {};
afterEach(() => uninstall());

const snapshot = async () =>
  flagsSnapshotSchema.parse(await createLocalClient().snapshot('flags'));
const act = (
  action: string,
  args: { id: string; value: boolean | null } | null = null
) => createLocalClient().act('flags', action, args);

it("lists flagPig's flags and flips, saves and clears its overrides", async () => {
  const flagPig = fakeFlagPig();
  uninstall = registerFlagsSource({
    source: 'flagpig',
    flagPig: flagPig.client,
    entries: () => ENTRIES,
    peek: () => undefined,
  });

  expect(await snapshot()).toMatchObject({
    source: 'flagpig',
    writable: true,
    unsaved: false,
    flags: [
      { id: 'enable-gantt', value: false, origin: 'declared', saved: null },
      { id: 'enable-slides', value: true, origin: 'declared' },
      {
        id: 'ENABLE_PDF_TABS',
        kind: 'env',
        origin: 'default',
        overridable: false,
      },
    ],
  });

  await act('setOverride', { id: 'enable-gantt', value: true });
  const flipped = await snapshot();
  expect(flipped.unsaved).toBe(true);
  expect(flipped.flags[0]).toMatchObject({
    value: true,
    origin: 'override',
    declared: false,
  });

  await act('save');
  expect(flagPig.state.saved).toEqual({ 'enable-gantt': true });
  expect((await snapshot()).flags[0]).toMatchObject({ saved: true });

  await act('setOverride', { id: 'enable-gantt', value: null });
  expect(flagPig.state.live).toEqual({});
  await act('setOverride', { id: 'enable-slides', value: false });
  await act('clearOverrides');
  expect(flagPig.state.live).toEqual({});
  await expect(
    act('setOverride', { id: 'no-such-flag', value: true })
  ).rejects.toThrow('not declared');
});

it('is read only where flagPig does not answer, and without one', async () => {
  const flagPig = fakeFlagPig();
  flagPig.state.reachable = false;
  uninstall = registerFlagsSource({
    source: 'flagpig',
    flagPig: flagPig.client,
    entries: () => ENTRIES,
    peek: () => true,
  });
  expect(await snapshot()).toMatchObject({
    writable: false,
    note: expect.stringContaining('flagPig is not answering'),
    flags: [
      {
        id: 'enable-gantt',
        value: true,
        origin: 'flagpig',
        overridable: false,
      },
      {},
    ],
  });
  uninstall();

  uninstall = registerFlagsSource({
    source: 'posthog',
    entries: () => ENTRIES,
    peek: () => undefined,
  });
  expect(await snapshot()).toMatchObject({
    source: 'posthog',
    writable: false,
    note: expect.stringContaining('only on a local stack'),
    flags: [{ id: 'enable-gantt', value: false, origin: 'unanswered' }, {}],
  });
  await expect(act('save')).rejects.toThrow('only on a local stack');
});
