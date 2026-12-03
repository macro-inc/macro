import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';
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
  lastOpened?: string;
  known?: boolean;
  refresh?: () => Promise<void>;
};

/** Customers as the workspace drives it: landing opens the pipeline tab. */
function customers(setup: Setup) {
  const [denied, setDenied] = createSignal(setup.denied ?? true);
  const [tab, setTab] = createSignal(setup.tab ?? 'active');
  const [pipelineId, setPipelineId] = createSignal(setup.pipelineId);
  const [pipelines, setPipelines] = createSignal(setup.pipelines ?? []);
  const [loading, setLoading] = createSignal(setup.loading ?? false);
  const [known, setKnown] = createSignal(setup.known ?? true);
  const [lastOpened, setLastOpened] = createSignal(setup.lastOpened);
  const remembered: string[] = [];
  const landed: string[] = [];
  const refreshes = { count: 0 };
  return createRoot((dispose) => {
    const navigation = createSharedPipelineNavigation({
      denied,
      onDefaultTab: () => tab() === 'active',
      pipelineId,
      source: {
        pipelines,
        loading,
        refresh: async () => {
          refreshes.count += 1;
          await setup.refresh?.();
        },
      },
      lastOpened: {
        known,
        id: () => (known() ? lastOpened() : undefined),
        remember: (id) => {
          remembered.push(id);
          setLastOpened(id);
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
      refreshes,
      tab,
      setDenied,
      setTab,
      setPipelines,
      setLoading,
      setKnown,
      dispose,
    };
  });
}

it('opens Customers on the pipeline a denied member opened last, else the first listed', () => {
  const last = customers({
    pipelines: [pipeline('sales'), pipeline('renewals')],
    lastOpened: 'renewals',
  });
  expect(last.landed).toEqual(['renewals']);
  last.dispose();

  const unshared = customers({
    pipelines: [pipeline('sales'), pipeline('renewals')],
    lastOpened: 'unshared',
  });
  expect(unshared.landed).toEqual(['sales']);
  unshared.dispose();
});

it('shows the access-denied screen only once a denied member is known to have no pipeline', () => {
  const view = customers({ loading: true });
  expect(view.navigation.landing()).toBe(true);
  view.setLoading(false);
  expect(view.navigation.landing()).toBe(false);
  expect(view.landed).toEqual([]);
  view.dispose();

  const arriving = customers({ loading: true });
  arriving.setPipelines([pipeline('sales')]);
  arriving.setLoading(false);
  expect(arriving.landed).toEqual(['sales']);
  arriving.dispose();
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
  view.dispose();
});

it('lands when access is revoked on the default tab, never on a tab the URL names', () => {
  const revoked = customers({ denied: false, pipelines: [pipeline('sales')] });
  expect(revoked.landed).toEqual([]);
  revoked.setDenied(true);
  expect(revoked.landed).toEqual(['sales']);
  revoked.dispose();

  const people = customers({ tab: 'people', pipelines: [pipeline('sales')] });
  expect(people.landed).toEqual([]);
  expect(people.navigation.landing()).toBe(false);
  people.dispose();
});

it('remembers the pipeline shown, including one opened before the person is known', () => {
  const shown = customers({
    denied: false,
    tab: 'pipeline',
    pipelineId: 'sales',
    pipelines: [pipeline('sales')],
  });
  expect(shown.remembered).toEqual(['sales']);
  shown.dispose();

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
  early.dispose();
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
  await vi.waitFor(() => expect(view.navigation.lookingUp()).toBe(false));
  view.setPipelines([pipeline('sales')]);
  expect(view.refreshes.count).toBe(1);
  view.dispose();
});
