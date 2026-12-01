import { queryClient } from '@queries/client';
import type { DatabaseDetail } from '@service-storage/generated/schemas/databaseDetail';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import {
  err,
  errAsync,
  ok,
  okAsync,
  type Result,
  ResultAsync,
} from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SyncDialog } from '../component/SyncDialog';
import { SyncedDatabaseDialog } from './SyncedDatabaseDialog';

/** Requests the stand-in services saw, and the answers they still owe. */
const world = vi.hoisted(() => ({
  databaseCreates: [] as string[],
  syncCreates: [] as { databaseId: string; id: string }[],
  /** Sync creates held until the test settles them; others succeed at once. */
  heldSyncCreates: 0,
  settle: [] as ((outcome: 'ok' | 'lost') => void)[],
  /** Syncs the stand-in cognition has made, as GET lists them. */
  made: [] as object[],
  /** Ids of stopped syncs, which cognition never accepts again. */
  stopped: new Set<string>(),
  /** Sync creates that commit but whose response is lost. */
  lostResponses: 0,
}));

vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user-1' }));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: vi.fn() }),
}));
vi.mock('@app/lib/analytics', () => ({ analytics: { track: vi.fn() } }));
vi.mock('@queries/storage/databases', () => ({
  invalidateDatabase: () => Promise.resolve(),
}));
vi.mock('../../../lib/core/component/Toast/Toast', () => ({
  toast: { failure: vi.fn(), success: vi.fn() },
}));
vi.mock('@service-storage/databases', () => ({
  databasesClient: {
    create: (request: { id: string }) => {
      world.databaseCreates.push(request.id);
      return okAsync({ id: request.id });
    },
  },
}));
vi.mock('@service-cognition/database-syncs', async (original) => ({
  ...(await original<object>()),
  databaseSyncsClient: {
    listSources: () =>
      okAsync({
        granola: { connected: true },
        notion: { connected: false, dataSources: [] },
      }),
    list: (databaseId: string) =>
      okAsync(
        world.made.filter(
          (sync) => (sync as { databaseId: string }).databaseId === databaseId
        )
      ),
    delete: (_databaseId: string, syncId: string) => {
      world.made = world.made.filter(
        (sync) => (sync as { id: string }).id !== syncId
      );
      world.stopped.add(syncId);
      return okAsync(undefined);
    },
    create: (databaseId: string, request: { id: string }) => {
      world.syncCreates.push({ databaseId, id: request.id });
      const existing = world.made.find(
        (made) => (made as { id: string }).id === request.id
      );
      if (existing) return okAsync(existing);
      // One live sync per source in a database: a create under another id
      // answers it.
      const live = world.made.find(
        (made) => (made as { databaseId: string }).databaseId === databaseId
      );
      if (live) return okAsync(live);
      if (world.stopped.has(request.id)) {
        return errAsync([
          { code: 'SYNC_ID_TAKEN', message: 'The sync id is taken' },
        ]);
      }
      const sync = {
        id: request.id,
        databaseId,
        tableId: `table-${request.id}`,
        source: { kind: 'granola_meetings' },
        status: { state: 'pending' },
        columns: [],
        detachedColumns: [],
        lastSyncedAt: null,
        createdAt: '2026-12-01T00:00:00Z',
        createdBy: 'user-1',
      };
      if (world.lostResponses > 0) {
        world.lostResponses -= 1;
        world.made.push(sync);
        return errAsync([{ code: 'NETWORK_ERROR', message: 'lost' }]);
      }
      if (world.heldSyncCreates === 0) {
        world.made.push(sync);
        return okAsync(sync);
      }
      world.heldSyncCreates -= 1;
      return new ResultAsync(
        new Promise<Result<typeof sync, { code: string; message: string }[]>>(
          (resolve) => {
            world.settle.push((outcome) =>
              resolve(
                outcome === 'ok'
                  ? ok(sync)
                  : err([{ code: 'NETWORK_ERROR', message: 'lost' }])
              )
            );
          }
        )
      );
    },
  },
}));

const detail = {
  database: { id: 'database-existing', name: 'Roadmap' },
  tables: [],
} as unknown as DatabaseDetail;

function picker() {
  return render(() => (
    <QueryClientProvider client={queryClient}>
      <SyncedDatabaseDialog
        open
        onOpenChange={vi.fn()}
        createdFrom="test"
        onCreated={vi.fn()}
      />
    </QueryClientProvider>
  ));
}

function syncDialog() {
  return render(() => (
    <QueryClientProvider client={queryClient}>
      <SyncDialog detail={detail} onTableAdded={vi.fn()} onClose={vi.fn()} />
    </QueryClientProvider>
  ));
}

async function chooseGranola() {
  fireEvent.click(await screen.findByRole('button', { name: 'Sync' }));
}

const storedAttempts = () =>
  Object.keys(sessionStorage).filter((key) =>
    key.startsWith('macro.synced-database-attempt.')
  );

beforeEach(() => {
  world.databaseCreates = [];
  world.syncCreates = [];
  world.heldSyncCreates = 0;
  world.settle = [];
  world.made = [];
  world.stopped = new Set();
  world.lostResponses = 0;
  sessionStorage.clear();
  queryClient.clear();
});

afterEach(() => cleanup());

describe('sync pickers while a choice is pending', () => {
  it('keeps the integrations link from leaving mid-create', async () => {
    const onOpenChange = vi.fn();
    world.heldSyncCreates = 1;
    render(() => (
      <QueryClientProvider client={queryClient}>
        <SyncedDatabaseDialog
          open
          onOpenChange={onOpenChange}
          createdFrom="test"
          onCreated={vi.fn()}
        />
      </QueryClientProvider>
    ));
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(1));

    const link = screen.getByRole('button', {
      name: 'Connect it in Settings → Integrations',
    });
    fireEvent.click(link);

    expect((link as HTMLButtonElement).disabled).toBe(true);
    expect(onOpenChange).not.toHaveBeenCalled();
  });

  it('never brings back an attempt another picker finished, so the next create is new', async () => {
    world.heldSyncCreates = 1;
    const first = picker();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(1));
    first.unmount();

    const second = picker();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(2));
    await waitFor(() => expect(storedAttempts()).toEqual([]));
    second.unmount();

    world.settle[0]?.('lost');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(storedAttempts()).toEqual([]);

    picker();
    await chooseGranola();
    await waitFor(() => expect(world.databaseCreates).toHaveLength(3));
    expect(world.databaseCreates[1]).toBe(world.databaseCreates[0]);
    expect(world.databaseCreates[2]).not.toBe(world.databaseCreates[0]);
  });

  it('retries a pending add-table sync id when the dialog is reopened', async () => {
    world.heldSyncCreates = 1;
    const first = syncDialog();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(1));
    first.unmount();

    syncDialog();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(2));

    expect(world.syncCreates[1]).toEqual(world.syncCreates[0]);
    world.settle[0]?.('ok');
  });

  it('adds with a new id after a sync whose response was lost is stopped', async () => {
    world.lostResponses = 1;
    const first = syncDialog();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(1));
    first.unmount();

    syncDialog();
    fireEvent.click(
      await screen.findByRole('button', { name: 'Stop syncing' })
    );
    await waitFor(() => expect(world.made).toHaveLength(0));
    await chooseGranola();
    await waitFor(() => expect(world.made).toHaveLength(1));

    expect(world.syncCreates).toHaveLength(2);
    expect(world.syncCreates[1]?.id).not.toBe(world.syncCreates[0]?.id);
  });

  it('renews a saved id cognition refuses as taken, and adds the table', async () => {
    world.lostResponses = 1;
    const first = syncDialog();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(1));
    first.unmount();
    // Stopped elsewhere, before this tab saw it listed.
    const lostId = world.syncCreates[0]?.id ?? '';
    world.made = [];
    world.stopped.add(lostId);

    syncDialog();
    await chooseGranola();
    await waitFor(() => expect(world.made).toHaveLength(1));

    expect(world.syncCreates.map(({ id }) => id)).toEqual([
      lostId,
      lostId,
      expect.not.stringMatching(lostId),
    ]);
  });

  it('finishes the same database after its lost-response sync was seen in Synced tables', async () => {
    world.lostResponses = 1;
    const first = picker();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(1));
    first.unmount();
    const made = world.syncCreates[0];

    // The user opens the new database's Synced tables, which lists the sync.
    const existing = render(() => (
      <QueryClientProvider client={queryClient}>
        <SyncDialog
          detail={
            {
              database: { id: made?.databaseId, name: 'Granola meetings' },
              tables: [],
            } as unknown as DatabaseDetail
          }
          onTableAdded={vi.fn()}
          onClose={vi.fn()}
        />
      </QueryClientProvider>
    ));
    await screen.findByRole('button', { name: 'Stop syncing' });
    existing.unmount();

    picker();
    await chooseGranola();
    await waitFor(() => expect(world.databaseCreates).toHaveLength(2));
    await waitFor(() => expect(world.syncCreates).toHaveLength(2));

    expect(world.databaseCreates[1]).toBe(world.databaseCreates[0]);
    expect(world.syncCreates[1]).toEqual(made);
    expect(world.made).toHaveLength(1);
    await waitFor(() => expect(storedAttempts()).toEqual([]));
  });

  it('finishes in the replacement when the lost sync was stopped and re-added', async () => {
    world.lostResponses = 1;
    const first = picker();
    await chooseGranola();
    await waitFor(() => expect(world.syncCreates).toHaveLength(1));
    first.unmount();
    const lost = world.syncCreates[0];

    // In Synced tables: stop the sync, then add Granola again.
    const existing = render(() => (
      <QueryClientProvider client={queryClient}>
        <SyncDialog
          detail={
            {
              database: { id: lost?.databaseId, name: 'Granola meetings' },
              tables: [],
            } as unknown as DatabaseDetail
          }
          onTableAdded={vi.fn()}
          onClose={vi.fn()}
        />
      </QueryClientProvider>
    ));
    fireEvent.click(
      await screen.findByRole('button', { name: 'Stop syncing' })
    );
    await waitFor(() => expect(world.made).toHaveLength(0));
    await chooseGranola();
    await waitFor(() => expect(world.made).toHaveLength(1));
    existing.unmount();
    const replacement = (world.made[0] as { id: string }).id;

    picker();
    await chooseGranola();
    await waitFor(() => expect(storedAttempts()).toEqual([]));

    expect(world.made.map((sync) => (sync as { id: string }).id)).toEqual([
      replacement,
    ]);
    expect(new Set(world.databaseCreates)).toEqual(new Set([lost?.databaseId]));
  });

  it("offers Granola to an editor whose own meetings aren't synced yet", async () => {
    world.made = [
      {
        id: 'bobs-sync',
        databaseId: 'database-existing',
        tableId: 'bobs-table',
        source: { kind: 'granola_meetings' },
        status: { state: 'synced' },
        columns: [],
        detachedColumns: [],
        lastSyncedAt: null,
        createdAt: '2026-12-01T00:00:00Z',
        createdBy: 'user-2',
      },
    ];

    syncDialog();

    expect(await screen.findByRole('button', { name: 'Sync' })).toBeTruthy();
    expect(screen.queryByText('Already synced')).toBeNull();
  });
});
