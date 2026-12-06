import { batch, createRoot, createSignal } from 'solid-js';
import { expect, it, onTestFinished } from 'vitest';
import type { Pipeline } from '../core/pipeline';
import { createSharedPipelineNavigation } from './shared-pipelines';

function pipeline(id: string): Pipeline {
  return {
    id,
    teamId: 'team',
    name: id,
    userId: 'owner',
    recordType: 'company',
    databaseId: `${id}-database`,
    tableId: `${id}-table`,
    primaryColumnId: 'company',
    sharing: 'private',
    grant: 'view',
    createdAt: '2026-10-01T00:00:00Z',
    trashedAt: null,
  };
}

type Setup = {
  denied?: boolean;
  /** The tab Customers shows; 'active' is its default, Companies. */
  tab?: string;
  pipelineId?: string;
  pipelines?: Pipeline[];
  loading?: boolean;
  /** The list has been read; false for a query that is disabled or cleared. */
  ready?: boolean;
  /** The list's last read failed. */
  error?: boolean;
  lastOpened?: string;
  known?: boolean;
  refresh?: () => Promise<void>;
};

/** Customers as the workspace drives it: landing opens the pipeline tab. */
function customers(setup: Setup) {
  const [denied, setDenied] = createSignal(setup.denied ?? true);
  const [tab, setTab] = createSignal(setup.tab ?? 'active');
  const [pipelineId, setPipelineId] = createSignal(setup.pipelineId);
  const [loading, setLoading] = createSignal(setup.loading ?? false);
  const [error, setError] = createSignal(setup.error ?? false);
  let reads = 0;
  const [list, setList] = createSignal<{
    pipelines: Pipeline[];
    readAt?: number;
  }>({
    pipelines: setup.pipelines ?? [],
    readAt: (setup.ready ?? !setup.loading) ? reads++ : undefined,
  });
  /** A read from the server: a new list with a new read time. */
  const read = (pipelines: Pipeline[]) =>
    setList({ pipelines, readAt: reads++ });
  /** The query cache drops the list, as an access change does. */
  const clear = () => setList({ pipelines: [] });
  const [known, setKnown] = createSignal(setup.known ?? true);
  const [lastOpened, setLastOpened] = createSignal(setup.lastOpened);
  const remembered: string[] = [];
  const landed: string[] = [];
  const forgotten = { count: 0 };
  const refreshes = { count: 0 };
  return createRoot((dispose) => {
    onTestFinished(dispose);
    const navigation = createSharedPipelineNavigation({
      denied,
      onDefaultTab: () => tab() === 'active',
      pipelineId,
      source: {
        pipelines: () => list().pipelines,
        loading,
        error,
        readAt: () => list().readAt,
        refresh: () => {
          refreshes.count += 1;
          return setup.refresh?.() ?? Promise.resolve();
        },
      },
      lastOpened: {
        known,
        id: () => (known() ? lastOpened() : undefined),
        remember: (id) => {
          remembered.push(id);
          setLastOpened(id);
        },
        forget: () => {
          forgotten.count += 1;
          setLastOpened(undefined);
        },
      },
      land: (id) => {
        landed.push(id);
        setTab('pipeline');
        setPipelineId(id);
      },
    });
    return {
      navigation,
      landed,
      remembered,
      forgotten,
      lastOpened,
      refreshes,
      tab,
      setDenied,
      setTab,
      read,
      clear,
      setLoading,
      setError,
      setKnown,
    };
  });
}

it('opens Customers on the pipeline a denied member opened last, else the first listed', () => {
  const last = customers({
    pipelines: [pipeline('sales'), pipeline('renewals')],
    lastOpened: 'renewals',
  });
  expect(last.landed).toEqual(['renewals']);

  const unshared = customers({
    pipelines: [pipeline('sales'), pipeline('renewals')],
    lastOpened: 'unshared',
  });
  expect(unshared.landed).toEqual(['sales']);
});

it('shows the access-denied screen only once a denied member is known to have no pipeline', () => {
  const view = customers({ loading: true });
  expect(view.navigation.landing()).toBe(true);
  view.setLoading(false);
  expect(view.navigation.landing()).toBe(false);
  expect(view.landed).toEqual([]);

  const arriving = customers({ loading: true });
  expect(arriving.landed).toEqual([]);
  batch(() => {
    arriving.read([pipeline('sales')]);
    arriving.setLoading(false);
  });
  expect(arriving.landed).toEqual(['sales']);
});

it('waits for the signed-in person before choosing the pipeline to land on', () => {
  const view = customers({
    pipelines: [pipeline('sales'), pipeline('renewals')],
    lastOpened: 'renewals',
    known: false,
  });
  expect(view.landed).toEqual([]);
  expect(view.navigation.landing()).toBe(true);
  view.setKnown(true);
  expect(view.landed).toEqual(['renewals']);
});

it('never lands on a tab the URL names', () => {
  const people = customers({ tab: 'people', pipelines: [pipeline('sales')] });
  expect(people.landed).toEqual([]);
  expect(people.navigation.landing()).toBe(false);
});

it('lands after access is revoked with Customers open only on a list read after the revoke', async () => {
  const reading = Promise.withResolvers<void>();
  const view = customers({
    denied: false,
    pipelines: [pipeline('team'), pipeline('shared')],
    refresh: () => reading.promise,
  });
  view.setDenied(true);
  expect(view.refreshes.count).toBe(1);
  expect(view.navigation.landing()).toBe(true);
  // The access change cancels the re-read: the refresh settles on the old list.
  reading.resolve();
  await reading.promise;
  expect(view.landed).toEqual([]);
  expect(view.navigation.landing()).toBe(true);
  view.clear();
  expect(view.landed).toEqual([]);
  view.read([pipeline('shared')]);
  expect(view.landed).toEqual(['shared']);
  expect(view.remembered).toEqual(['shared']);
});

it('shows the access-denied screen, not a cached pipeline, when the read after a revoke fails', () => {
  const view = customers({
    denied: false,
    pipelines: [pipeline('team'), pipeline('shared')],
  });
  view.setDenied(true);
  view.setError(true);
  expect(view.landed).toEqual([]);
  expect(view.navigation.landing()).toBe(false);
  batch(() => {
    view.setError(false);
    view.read([pipeline('shared')]);
  });
  expect(view.landed).toEqual(['shared']);
});

it('forgets a remembered pipeline once a list read after the revoke lacks it and the route has read it again', async () => {
  const lookup = Promise.withResolvers<void>();
  const view = customers({
    denied: false,
    tab: 'pipeline',
    pipelineId: 'team',
    pipelines: [pipeline('team'), pipeline('shared')],
    refresh: () => lookup.promise,
  });
  expect(view.remembered).toEqual(['team']);
  view.setDenied(true);
  view.clear();
  view.read([pipeline('shared')]);
  expect(view.navigation.lookingUp()).toBe(true);
  expect(view.forgotten.count).toBe(0);
  lookup.resolve();
  await lookup.promise;
  expect(view.lastOpened()).toBeUndefined();
  expect(view.remembered).toEqual(['team']);
});

it('remembers nothing from the list held when access was revoked', () => {
  const view = customers({
    denied: false,
    tab: 'pipeline',
    pipelineId: 'team',
    pipelines: [pipeline('team'), pipeline('shared')],
    known: false,
  });
  view.setDenied(true);
  view.setKnown(true);
  expect(view.remembered).toEqual([]);
  view.read([pipeline('shared')]);
  expect(view.remembered).toEqual([]);
});

it('keeps a linked pipeline remembered until a list read after its lookup lacks it', async () => {
  const lookup = Promise.withResolvers<void>();
  const view = customers({
    tab: 'pipeline',
    pipelineId: 'renewals',
    pipelines: [pipeline('sales')],
    lastOpened: 'renewals',
    refresh: () => lookup.promise,
  });
  expect(view.navigation.lookingUp()).toBe(true);
  // A cancelled or failed lookup settles without reading the list.
  lookup.resolve();
  await lookup.promise;
  expect(view.forgotten.count).toBe(0);
  view.read([pipeline('sales')]);
  expect(view.lastOpened()).toBeUndefined();
});

it('keeps the remembered pipeline while the list cannot be read', () => {
  const view = customers({
    tab: 'people',
    pipelines: [pipeline('sales')],
    lastOpened: 'renewals',
    error: true,
  });
  expect(view.forgotten.count).toBe(0);
  expect(view.lastOpened()).toBe('renewals');
});

it('keeps the remembered pipeline while the list is not ready', async () => {
  const cold = customers({ ready: false, lastOpened: 'renewals' });
  expect(cold.forgotten.count).toBe(0);
  cold.read([pipeline('sales'), pipeline('renewals')]);
  expect(cold.landed).toEqual(['renewals']);

  const reading = Promise.withResolvers<void>();
  const people = customers({
    denied: false,
    tab: 'people',
    pipelines: [pipeline('sales'), pipeline('renewals')],
    lastOpened: 'renewals',
    refresh: () => reading.promise,
  });
  people.setDenied(true);
  // The access change cancels the re-read, then clears the list and reads it.
  reading.resolve();
  await reading.promise;
  people.clear();
  expect(people.forgotten.count).toBe(0);
  people.read([pipeline('sales'), pipeline('renewals')]);
  expect(people.lastOpened()).toBe('renewals');
});

it('remembers the pipeline shown, including one opened before the person is known', () => {
  const shown = customers({
    denied: false,
    tab: 'pipeline',
    pipelineId: 'sales',
    pipelines: [pipeline('sales')],
  });
  expect(shown.remembered).toEqual(['sales']);

  const early = customers({
    denied: false,
    tab: 'pipeline',
    pipelineId: 'sales',
    pipelines: [pipeline('sales')],
    known: false,
  });
  expect(early.remembered).toEqual([]);
  early.setKnown(true);
  expect(early.remembered).toEqual(['sales']);
});

it('reads the list again, once, before calling a linked pipeline unavailable', async () => {
  const reading = Promise.withResolvers<void>();
  const view = customers({
    tab: 'pipeline',
    pipelineId: 'renewals',
    pipelines: [pipeline('sales')],
    refresh: () => reading.promise,
  });
  expect(view.refreshes.count).toBe(1);
  expect(view.navigation.lookingUp()).toBe(true);
  reading.resolve();
  await reading.promise;
  expect(view.navigation.lookingUp()).toBe(false);
  view.read([pipeline('sales')]);
  expect(view.refreshes.count).toBe(1);
});
