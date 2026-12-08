import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createBrowserHistory } from '../history/browser';
import { createMemoryHistory } from '../history/memory';
import {
  createForgottenEntries,
  createShownLocations,
  readSlice,
  STATE_KEY,
  STEP_TIMEOUT_MS,
  toMountLocation,
} from '../history/shared';
import {
  createSolidRouterHistory,
  type SolidRouterHistoryOptions,
} from '../history/solid-router';
import type { ExternalChange, InterceptHandler } from '../history/types';
import { decodePanes, parseLocation } from '../routes/codec';
import { createRoutesManifest } from '../routes/manifest';
import type { ExternalLocation, PaneId } from '../routes/types';
import { createFakeSolidRouter } from './fake-solid-router';
import { appRoutes } from './fixtures';

const stateFor = (entry: string) => ({
  panes: [{ pane: 'p1' as PaneId, entry }],
});
const at = (path: string, entry = 'e1'): ExternalLocation => ({
  ...parseLocation(path),
  state: stateFor(entry),
});

/** Resolves once `count` popstate events have fired. */
const popstates = (count: number) =>
  new Promise<void>((resolve) => {
    let left = count;
    const onPop = () => {
      left -= 1;
      if (left > 0) return;

      window.removeEventListener('popstate', onPop);
      resolve();
    };
    window.addEventListener('popstate', onPop);
  });

beforeEach(() => window.sessionStorage.clear());

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('history helpers', () => {
  it('matches the base on a segment boundary', () => {
    expect(toMountLocation('/app', '/app')?.path).toBe('/');
    expect(toMountLocation('/app/mail', '/app')?.path).toBe('/mail');
    expect(toMountLocation('/application', '/app')).toBeUndefined();
  });

  it('reads only non-negative whole history indexes', () => {
    const slice = (index: unknown) => ({ [STATE_KEY]: { index } });
    expect(readSlice(slice(2))?.index).toBe(2);
    expect(readSlice(slice(-1))).toBeUndefined();
    expect(readSlice(slice(1.5))).toBeUndefined();
    expect(readSlice(slice(Number.NaN))).toBeUndefined();
  });
});

describe('forgotten entries', () => {
  it('still forgets entries where storage refuses them', () => {
    const deny = () => {
      throw new Error('denied');
    };
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(deny);
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(deny);
    const forgotten = createForgottenEntries(window.sessionStorage);
    forgotten.add(['e1']);
    expect(forgotten.shows(at('/a', 'e1'))).toBe(true);
    expect(forgotten.shows(at('/a', 'e2'))).toBe(false);
  });

  it('keeps an entry forgotten until every removal releases it', () => {
    const forgotten = createForgottenEntries(window.sessionStorage);
    const releaseFirst = forgotten.add(['e1']);
    const releaseSecond = forgotten.add(['e1', 'e2']);

    releaseSecond();
    expect(forgotten.shows(at('/a', 'e1'))).toBe(true);
    expect(forgotten.shows(at('/b', 'e2'))).toBe(false);
    releaseSecond();
    expect(forgotten.shows(at('/a', 'e1'))).toBe(true);

    releaseFirst();
    expect(forgotten.shows(at('/a', 'e1'))).toBe(false);
  });

  it('does not release an entry forgotten before a reload', () => {
    createForgottenEntries(window.sessionStorage).add(['e1']);
    const reloaded = createForgottenEntries(window.sessionStorage);
    reloaded.add(['e1'])();

    expect(reloaded.shows(at('/a', 'e1'))).toBe(true);
    expect(
      createForgottenEntries(window.sessionStorage).shows(at('/a', 'e1'))
    ).toBe(true);
  });

  it('stops forgetting what it was told to, after a reload too', () => {
    const forgotten = createForgottenEntries(window.sessionStorage);
    const remember = forgotten.add(['e1', 'e2']);
    forgotten.add(['e3']);

    remember();
    expect(forgotten.shows(at('/a', 'e1'))).toBe(false);
    expect(forgotten.shows(at('/a', 'e3'))).toBe(true);
    const reloaded = createForgottenEntries(window.sessionStorage);
    expect(reloaded.shows(at('/a', 'e2'))).toBe(false);
    expect(reloaded.shows(at('/a', 'e3'))).toBe(true);
  });
});

describe('shown locations', () => {
  it('keeps what each browser entry last showed through a reload, without pane state', () => {
    const before = createShownLocations(window.sessionStorage);
    before.add(
      {
        ...parseLocation('/mail'),
        state: {
          panes: [{ pane: 'p1' as PaneId, entry: 'e1', state: { scroll: 40 } }],
        },
      },
      0
    );
    before.add(at('/drive', 'e2'), 1);
    before.add(at('/mail/t1', 'e1'), 0);
    before.add(parseLocation('/outside'), 2);

    const reloaded = createShownLocations(window.sessionStorage);
    expect(reloaded.list()).toEqual([at('/drive', 'e2'), at('/mail/t1', 'e1')]);
  });

  it('drops what a host entry showed once a replace overwrites it', () => {
    const shown = createShownLocations(window.sessionStorage);
    shown.add(at('/drive', 'e1'), 0);
    shown.add(at('/mail', 'e2'), 1);
    shown.add(at('/mail/t1', 'e3'), 1, at('/mail', 'e2'));

    expect(createShownLocations(window.sessionStorage).list()).toEqual([
      at('/drive', 'e1'),
      at('/mail/t1', 'e3'),
    ]);
  });

  it('drops the overwritten record when a replacement has no pane state', () => {
    const shown = createShownLocations(window.sessionStorage);
    shown.add(at('/mail', 'e1'), 0);
    shown.add(at('/mail/t1', 'e2'), 1);
    shown.add(parseLocation('/outside'), 1, at('/mail/t1', 'e2'));

    expect(createShownLocations(window.sessionStorage).list()).toEqual([
      at('/mail', 'e1'),
    ]);
  });

  it('keeps another browser entry showing the same pane entry after a replace', () => {
    const shown = createShownLocations(window.sessionStorage);
    shown.add(at('/mail', 'e1'), 0);
    shown.add(at('/mail/t1', 'e2'), 1);
    shown.add(at('/mail', 'e1'), 1, at('/mail/t1', 'e2'));
    shown.add(at('/drive', 'e3'), 1, at('/mail', 'e1'));

    expect(createShownLocations(window.sessionStorage).list()).toEqual([
      at('/mail', 'e1'),
      at('/drive', 'e3'),
    ]);
  });

  it('keeps entries from an earlier document when its history index restarts', () => {
    createShownLocations(window.sessionStorage).add(at('/mail', 'e1'), 0);
    const reloaded = createShownLocations(window.sessionStorage);
    reloaded.add(at('/drive', 'e2'), 0);

    expect(createShownLocations(window.sessionStorage).list()).toEqual([
      at('/mail', 'e1'),
      at('/drive', 'e2'),
    ]);
  });

  it('keeps only the newest locations', () => {
    const shown = createShownLocations(window.sessionStorage);
    for (let entry = 0; entry <= 100; entry += 1) {
      shown.add(at(`/md/${entry}`, `e${entry}`), entry);
    }

    const kept = createShownLocations(window.sessionStorage).list();
    expect(kept).toHaveLength(100);
    expect(kept[0]).toEqual(at('/md/1', 'e1'));
    expect(kept.at(-1)).toEqual(at('/md/100', 'e100'));
  });

  it('starts over from a record it cannot read', () => {
    window.sessionStorage.setItem(`${STATE_KEY}:shown`, '{');
    expect(createShownLocations(window.sessionStorage).list()).toEqual([]);

    window.sessionStorage.setItem(
      `${STATE_KEY}:shown`,
      JSON.stringify([
        { index: 0, location: { path: '/mail' } },
        { index: 1, location: at('/drive', 'e2') },
        null,
      ])
    );
    expect(createShownLocations(window.sessionStorage).list()).toEqual([
      at('/drive', 'e2'),
    ]);
  });
});

describe('memory history', () => {
  it('never reports its own writes', () => {
    const history = createMemoryHistory('/a');
    const listener = vi.fn();
    history.subscribe(listener);
    history.write(at('/b'), { mode: 'push' });
    history.write(at('/c'), { mode: 'replace' });
    expect(listener).not.toHaveBeenCalled();
    expect(history.entries().map((entry) => entry.path)).toEqual(['/a', '/c']);
  });

  it('reports traversal and reverts it', async () => {
    const history = createMemoryHistory('/a');
    history.write(at('/b'), { mode: 'push' });
    const changes: ExternalChange[] = [];
    history.subscribe((change) => changes.push(change));
    history.back();
    expect(changes.map((change) => change.location.path)).toEqual(['/a']);
    await changes[0]!.revert();
    expect(history.read().path).toBe('/b');
  });

  it('passes over forgotten entries on Back and Forward', () => {
    const history = createMemoryHistory(at('/a', 'e1'));
    history.write(at('/b', 'e2'), { mode: 'push' });
    history.write(at('/c', 'e3'), { mode: 'push' });
    const changes: ExternalChange[] = [];
    history.subscribe((change) => changes.push(change));
    history.forget(['e2']);

    history.back();
    expect(history.index()).toBe(0);
    history.forward();
    expect(history.index()).toBe(2);
    expect(changes.map((change) => change.location.path)).toEqual(['/a', '/c']);
  });

  it('stays put when only forgotten entries lie that way', () => {
    const history = createMemoryHistory(at('/a', 'e1'));
    history.write(at('/b', 'e2'), { mode: 'push' });
    const listener = vi.fn();
    history.subscribe(listener);
    history.forget(['e1']);

    history.back();
    expect(history.index()).toBe(1);
    expect(listener).not.toHaveBeenCalled();
  });

  it('lets interceptors veto outside navigations', async () => {
    const history = createMemoryHistory('/a');
    const listener = vi.fn();
    history.subscribe(listener);
    const stop = history.intercept(() => false);
    await expect(history.navigate('/x')).resolves.toBe(false);
    expect(history.read().path).toBe('/a');
    stop();
    history.intercept(async () => true);
    await expect(history.navigate('/y')).resolves.toBe(true);
    expect(listener).toHaveBeenCalledOnce();
    expect(history.read().path).toBe('/y');
  });
});

describe('browser history', () => {
  beforeEach(() => window.history.replaceState(null, '', '/app/home'));

  it('reads mount-relative locations and records positions on write', () => {
    const history = createBrowserHistory({ base: '/app' });
    expect(history.read()).toMatchObject({ path: '/home' });
    history.write(at('/mail?x=1'), { mode: 'push' });
    expect(window.location.pathname).toBe('/app/mail');
    expect(window.history.state.__splitRouter).toEqual({
      index: 1,
      value: stateFor('e1'),
    });
    expect(history.read()).toEqual({
      path: '/mail',
      search: '?x=1',
      hash: '',
      state: stateFor('e1'),
    });
    expect(history.href({ path: '/mail', search: '?q=1', hash: '' })).toBe(
      '/app/mail?q=1'
    );
  });

  it('reports back/forward, and a revert returns to the previous entry', async () => {
    const history = createBrowserHistory({ base: '/app' });
    history.write(at('/home', 'e1'), { mode: 'replace' });
    history.write(at('/mail', 'e2'), { mode: 'push' });
    const changes: ExternalChange[] = [];
    history.subscribe((change) => changes.push(change));

    const popped = () =>
      new Promise((resolve) =>
        window.addEventListener('popstate', resolve, { once: true })
      );
    const back = popped();
    window.history.back();
    await back;
    expect(changes.map((change) => change.location.path)).toEqual(['/home']);

    await changes[0]!.revert();
    expect(window.location.pathname).toBe('/app/mail');
    expect(changes.map((change) => change.location.path)).toEqual([
      '/home',
      '/mail',
    ]);
  });

  it('passes over entries the router forgot, Back and Forward', async () => {
    const history = createBrowserHistory({ base: '/app' });
    history.write(at('/home', 'e1'), { mode: 'replace' });
    history.write(at('/project', 'e2'), { mode: 'push' });
    history.write(at('/mail', 'e3'), { mode: 'push' });
    const changes: ExternalChange[] = [];
    const stop = history.subscribe((change) => changes.push(change));
    history.forget?.(['e2']);

    const back = popstates(2);
    window.history.back();
    await back;
    expect(window.location.pathname).toBe('/app/home');

    const forward = popstates(2);
    window.history.forward();
    await forward;
    expect(window.location.pathname).toBe('/app/mail');
    expect(changes.map((change) => change.location.path)).toEqual([
      '/home',
      '/mail',
    ]);
    stop();
  });

  it('goes on past a forgotten first entry, out of the app', async () => {
    window.history.pushState(null, '', '/outside');
    window.history.pushState(null, '', '/app/project');
    const history = createBrowserHistory({ base: '/app' });
    history.write(at('/project', 'first-gone'), { mode: 'replace' });
    history.write(at('/doc', 'doc'), { mode: 'push' });
    const stop = history.subscribe(() => {});
    history.forget?.(['first-gone']);

    const back = popstates(2);
    window.history.back();
    await back;
    expect(window.location.pathname).toBe('/outside');
    stop();
  });

  it('returns to where it was when no entry is known past a forgotten one', async () => {
    const history = createBrowserHistory({ base: '/app' });
    history.write(at('/home', 'e1'), { mode: 'replace' });
    history.write(at('/project', 'e2'), { mode: 'push' });
    const changes: ExternalChange[] = [];
    const stop = history.subscribe((change) => changes.push(change));
    const back = popstates(1);
    window.history.back();
    await back;
    history.forget?.(['e2']);

    const forward = popstates(2);
    window.history.forward();
    await forward;
    expect(window.location.pathname).toBe('/app/home');
    expect(changes.map((change) => change.location.path)).not.toContain(
      '/project'
    );
    stop();
  });

  it('shows where Back started in a forgotten first entry nothing comes before', () => {
    const history = createBrowserHistory({ base: '/app' });
    history.write(at('/project', 'first-gone'), { mode: 'replace' });
    history.write(at('/projects', 'list'), { mode: 'push' });
    const changes: ExternalChange[] = [];
    const stop = history.subscribe((change) => changes.push(change));
    history.forget?.(['first-gone']);
    vi.useFakeTimers();
    // Back does nothing from a tab's first entry.
    vi.spyOn(window.history, 'go').mockImplementation(() => {});

    window.history.replaceState(
      { [STATE_KEY]: { index: 0, value: stateFor('first-gone') } },
      '',
      '/app/project'
    );
    window.dispatchEvent(new PopStateEvent('popstate'));
    vi.advanceTimersByTime(STEP_TIMEOUT_MS);

    expect(window.location.pathname).toBe('/app/projects');
    expect(readSlice(window.history.state)?.index).toBe(0);
    expect(changes).toEqual([]);
    expect(createShownLocations(window.sessionStorage).list()).toEqual([
      at('/projects', 'list'),
      at('/projects', 'list'),
    ]);
    history.write(at('/drive', 'drive'), { mode: 'push' });
    expect(readSlice(window.history.state)?.index).toBe(1);
    stop();
  });

  it('still passes over forgotten entries after a reload', async () => {
    const before = createBrowserHistory({ base: '/app' });
    before.write(at('/home', 'e1'), { mode: 'replace' });
    before.write(at('/project', 'e2'), { mode: 'push' });
    before.write(at('/mail', 'e3'), { mode: 'push' });
    before.forget?.(['e2']);

    const reloaded = createBrowserHistory({ base: '/app' });
    const changes: ExternalChange[] = [];
    const stop = reloaded.subscribe((change) => changes.push(change));
    const back = popstates(2);
    window.history.back();
    await back;
    expect(window.location.pathname).toBe('/app/home');
    expect(changes.map((change) => change.location.path)).toEqual(['/home']);
    stop();
  });

  it('rewrites legacy multi-pane paths through transformPath', () => {
    // Pre-`~` URLs listed each pane as a `type/id` pair in one path.
    const upgradeLegacy = (path: string) => {
      const segments = path.split('/').filter(Boolean);
      const pairs = segments.length >= 4 && segments.length % 2 === 0;
      if (!pairs) return path;
      const panes = [];
      for (let index = 0; index < segments.length; index += 2) {
        if (!['md', 'pdf', 'channel'].includes(segments[index]!)) return path;
        panes.push(`${segments[index]}/${segments[index + 1]}`);
      }
      return `/${panes.join('/~/')}`;
    };
    window.history.replaceState(null, '', '/app/md/a/pdf/b');
    const history = createBrowserHistory({
      base: '/app',
      transformPath: upgradeLegacy,
    });
    const decoded = decodePanes(
      createRoutesManifest(appRoutes),
      history.read()
    );
    expect(
      decoded.panes.map((pane) => pane.entry.location.route.matches[1]!.params)
    ).toEqual([
      { type: 'md', id: 'a' },
      { type: 'pdf', id: 'b' },
    ]);

    window.history.replaceState(null, '', '/app/drive/md/a');
    expect(history.read().path).toBe('/drive/md/a');
  });
});

describe('Solid Router history', () => {
  const adapterFor = (
    router: ReturnType<typeof createFakeSolidRouter>,
    options: Partial<SolidRouterHistoryOptions> = {}
  ) =>
    createSolidRouterHistory({
      location: router.location,
      navigate: router.navigate,
      beforeLeave: router.beforeLeave,
      base: '/app',
      ...options,
    });

  it('writes in a later task, merges writes, and skips its own write landing', () => {
    vi.useFakeTimers();
    const router = createFakeSolidRouter('/app/home');
    const listener = vi.fn();
    const { history, dispose } = createRoot((dispose) => {
      const history = adapterFor(router);
      history.subscribe(listener);
      return { history, dispose };
    });

    history.write(at('/mail'), { mode: 'push' });
    history.write(at('/mail/t1'), { mode: 'replace' });
    expect(router.calls).toEqual([]);
    vi.runAllTimers();

    expect(router.calls).toEqual([
      [
        '/mail/t1',
        {
          replace: false,
          scroll: false,
          state: { __splitRouter: { index: 1, value: stateFor('e1') } },
        },
      ],
    ]);
    expect(listener).not.toHaveBeenCalled();
    expect(history.read()).toEqual({
      path: '/mail/t1',
      search: '',
      hash: '',
      state: stateFor('e1'),
    });
    dispose();
  });

  it('strips the base and applies the path transform', () => {
    const router = createFakeSolidRouter('/app/s_abc');
    createRoot((dispose) => {
      const history = adapterFor(router, {
        transformPath: (path) => path.replace('s_abc', 'md/abc'),
      });
      expect(history.read().path).toBe('/md/abc');
      dispose();
    });
  });

  it('reports back/forward, and a revert settles once it has landed', async () => {
    vi.useFakeTimers();
    const router = createFakeSolidRouter('/app/home');
    const changes: ExternalChange[] = [];
    const { history, dispose } = createRoot((dispose) => {
      const history = adapterFor(router);
      history.subscribe((change) => changes.push(change));
      return { history, dispose };
    });
    history.write(at('/home', 'e1'), { mode: 'replace' });
    vi.runAllTimers();
    history.write(at('/mail', 'e2'), { mode: 'push' });
    vi.runAllTimers();

    router.traverse(-1);
    expect(changes.map((change) => change.location.path)).toEqual(['/home']);
    const reverted = changes[0]!.revert();
    expect(history.read().path).toBe('/home');
    await reverted;
    expect(router.calls.at(-1)).toEqual([1, undefined]);
    expect(history.read().path).toBe('/mail');
    expect(changes.map((change) => change.location.path)).toEqual([
      '/home',
      '/mail',
    ]);
    dispose();
  });

  it('passes over entries the router forgot, Back and Forward', async () => {
    vi.useFakeTimers();
    const router = createFakeSolidRouter('/app/home');
    const changes: ExternalChange[] = [];
    const { history, dispose } = createRoot((dispose) => {
      const history = adapterFor(router);
      history.subscribe((change) => changes.push(change));
      return { history, dispose };
    });
    history.write(at('/home', 'e1'), { mode: 'replace' });
    vi.runAllTimers();
    history.write(at('/project', 'e2'), { mode: 'push' });
    vi.runAllTimers();
    history.write(at('/mail', 'e3'), { mode: 'push' });
    vi.runAllTimers();
    history.forget?.(['e2']);

    router.pop(-1);
    await new Promise<void>((resolve) => queueMicrotask(resolve));
    expect(router.landed()).toBe('/app/home');
    router.pop(1);
    await new Promise<void>((resolve) => queueMicrotask(resolve));
    expect(router.landed()).toBe('/app/mail');
    expect(changes.map((change) => change.location.path)).toEqual([
      '/home',
      '/mail',
    ]);
    dispose();
  });

  it('remembers the entries Back and Forward land on, for after a reload', () => {
    vi.useFakeTimers();
    const router = createFakeSolidRouter('/app/home');
    const writer = adapterFor(router);
    writer.write(at('/home', 'e1'), { mode: 'replace' });
    vi.runAllTimers();
    writer.write(at('/project', 'e2'), { mode: 'push' });
    vi.runAllTimers();
    // As if the tab had shown them before it kept a record.
    window.sessionStorage.clear();

    const dispose = createRoot((dispose) => {
      adapterFor(router).subscribe(() => {});
      return dispose;
    });
    router.pop(-1);
    router.pop(1);
    dispose();

    const reloaded = adapterFor(router).shown?.() ?? [];
    expect(reloaded.map(({ path }) => path)).toEqual(['/home', '/project']);
  });

  it('shows where Back started in a forgotten first entry nothing comes before', async () => {
    vi.useFakeTimers();
    const router = createFakeSolidRouter('/app/project');
    const changes: ExternalChange[] = [];
    const { history, dispose } = createRoot((dispose) => {
      const history = adapterFor(router, { landedState: router.landedState });
      history.subscribe((change) => changes.push(change));
      return { history, dispose };
    });
    history.write(at('/project', 'first-gone'), { mode: 'replace' });
    vi.runAllTimers();
    history.write(at('/projects', 'list'), { mode: 'push' });
    vi.runAllTimers();
    history.forget?.(['first-gone']);

    router.pop(-1);
    await new Promise<void>((resolve) => queueMicrotask(resolve));
    vi.advanceTimersByTime(STEP_TIMEOUT_MS);

    expect(router.landed()).toBe('/app/projects');
    expect(readSlice(router.landedState())?.index).toBe(0);
    expect(router.entries()).toHaveLength(2);
    expect(changes).toEqual([]);
    dispose();
  });

  it('leaves the entry Back reached while its route is still loading', async () => {
    vi.useFakeTimers();
    const router = createFakeSolidRouter('/app/home');
    const { history, dispose } = createRoot((dispose) => {
      const history = adapterFor(router, { landedState: router.landedState });
      history.subscribe(() => {});
      return { history, dispose };
    });
    history.write(at('/home', 'e1'), { mode: 'replace' });
    vi.runAllTimers();
    history.write(at('/project', 'e2'), { mode: 'push' });
    vi.runAllTimers();
    history.write(at('/mail', 'e3'), { mode: 'push' });
    vi.runAllTimers();
    history.forget?.(['e2']);
    const release = router.holdLandings();

    router.pop(-1);
    await new Promise<void>((resolve) => queueMicrotask(resolve));
    vi.advanceTimersByTime(STEP_TIMEOUT_MS);
    release();

    expect(router.landed()).toBe('/app/home');
    expect(router.entries()[0]?.path).toBe('/app/home');
    dispose();
  });

  describe('in hash mode, as before', () => {
    const hashRouterAt = (intercept: InterceptHandler) => {
      vi.useFakeTimers();
      const router = createFakeSolidRouter('/app/home', [], { hash: true });
      const changes: ExternalChange[] = [];
      const { history, dispose } = createRoot((dispose) => {
        const history = adapterFor(router, {
          mode: 'hash',
          landedPath: router.landed,
          landedState: router.landedState,
        });
        history.subscribe((change) => changes.push(change));
        history.intercept?.(intercept);
        return { history, dispose };
      });
      history.write(at('/home', 'e1'), { mode: 'replace' });
      vi.runAllTimers();
      history.write(at('/project', 'e2'), { mode: 'push' });
      vi.runAllTimers();
      history.write(at('/mail', 'e3'), { mode: 'push' });
      vi.runAllTimers();

      return { router, history, changes, dispose };
    };

    it('reports Back without its entry, and forgets nothing', () => {
      const seen: (ExternalLocation | undefined)[] = [];
      const { router, history, changes, dispose } = hashRouterAt((location) => {
        seen.push(location);
        return location === undefined;
      });
      expect(history.forget).toBeUndefined();
      expect(history.skip).toBeUndefined();
      expect(history.shown).toBeUndefined();

      const back = router.pop(-1);
      expect(back.preventDefault).not.toHaveBeenCalled();
      expect(router.landed()).toBe('/app/project');
      expect(vi.getTimerCount()).toBe(0);
      expect(seen).toEqual([]);
      expect(changes.map((change) => change.location)).toEqual([
        { path: '/project', search: '', hash: '' },
      ]);

      history.write(at('/project', 'e4'), { mode: 'replace' });
      vi.runAllTimers();
      expect(router.calls.at(-1)).toEqual([
        '/project',
        {
          replace: true,
          scroll: false,
          state: { __splitRouter: { index: 3, value: stateFor('e4') } },
        },
      ]);
      dispose();
    });

    it('undoes a refused Back by writing its entry back over the one Back reached', async () => {
      const { router, changes, dispose } = hashRouterAt(
        (location) => location === undefined
      );
      router.pop(-1);

      await changes[0]!.revert();
      expect(router.calls.at(-1)).toEqual([
        '/mail',
        {
          replace: true,
          scroll: false,
          state: { __splitRouter: { index: 2, value: stateFor('e3') } },
        },
      ]);
      expect(router.landed()).toBe('/app/mail');
      dispose();
    });

    it('hands Forward to the router as a navigation, which takes it over', () => {
      const seen: (ExternalLocation | undefined)[] = [];
      const { router, changes, dispose } = hashRouterAt((location) => {
        seen.push(location);
        return location === undefined;
      });
      router.pop(-1);

      const forward = router.pop(1);
      expect(seen).toEqual([{ path: '/mail', search: '', hash: '' }]);
      expect(forward.preventDefault).toHaveBeenCalled();
      expect(forward.retry).not.toHaveBeenCalled();
      expect(router.landed()).toBe('/app/project');
      expect(changes).toHaveLength(1);
      dispose();
    });

    it('holds Forward while the router answers later, and lets it on only when allowed', async () => {
      const verdicts = [Promise.resolve(false), Promise.resolve(true)];
      const { router, changes, dispose } = hashRouterAt(
        () => verdicts.shift()!
      );
      router.pop(-1);

      const refused = router.pop(1);
      expect(refused.preventDefault).toHaveBeenCalled();
      await Promise.resolve();
      await Promise.resolve();
      expect(refused.retry).not.toHaveBeenCalled();

      const allowed = router.pop(1);
      expect(allowed.preventDefault).toHaveBeenCalled();
      await Promise.resolve();
      await Promise.resolve();
      expect(allowed.retry).toHaveBeenCalledWith(true);
      expect(changes).toHaveLength(1);
      dispose();
    });
  });

  it('reports every location under its base and ignores the rest', () => {
    const router = createFakeSolidRouter('/app/home');
    const listener = vi.fn();
    const dispose = createRoot((dispose) => {
      adapterFor(router).subscribe(listener);
      return dispose;
    });
    router.show('/elsewhere', undefined);
    expect(listener).not.toHaveBeenCalled();
    router.show('/app/login', undefined);
    expect(listener).toHaveBeenCalledOnce();
    dispose();
  });

  it('intercepts outside navigations through beforeLeave', async () => {
    const router = createFakeSolidRouter('/app/home');
    const verdicts: (boolean | Promise<boolean>)[] = [
      false,
      Promise.resolve(true),
      true,
    ];
    const seen: (ExternalLocation | undefined)[] = [];
    const dispose = createRoot((dispose) => {
      adapterFor(router).intercept?.((location) => {
        seen.push(location);
        return verdicts.shift()!;
      });
      return dispose;
    });

    const blocked = router.leave('/app/mail/t1');
    expect(blocked.preventDefault).toHaveBeenCalled();
    expect(seen[0]).toEqual({ path: '/mail/t1', search: '', hash: '' });

    const deferred = router.leave('/elsewhere');
    expect(seen[1]).toBeUndefined();
    expect(deferred.preventDefault).toHaveBeenCalled();
    await Promise.resolve();
    await Promise.resolve();
    expect(deferred.retry).toHaveBeenCalledWith(true);

    const allowed = router.leave('/app/mail');
    expect(allowed.preventDefault).not.toHaveBeenCalled();

    const traversal = router.leave(-1);
    expect(traversal.preventDefault).not.toHaveBeenCalled();
    expect(seen).toHaveLength(3);
    dispose();
  });
});
