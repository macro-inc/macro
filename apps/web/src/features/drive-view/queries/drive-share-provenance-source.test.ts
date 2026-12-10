import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { DriveSoupShareProvenanceDocument } from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DriveShareProvenance } from '../core/drive-share-provenance';
import {
  createDriveShareProvenanceSource,
  driveShareProvenanceInput,
  graphqlDriveShareProvenanceCacheRead,
  graphqlDriveShareProvenanceRead,
  type ReadCachedDriveShareProvenance,
  type ReadDriveShareProvenance,
} from './drive-share-provenance';

type Answer = { data?: unknown; error?: Error };
type Request = {
  ids: string[];
  resolve: (answer: Answer) => void;
};

const requests: Request[] = [];

const read = (initial: unknown) => {
  const filters = JSON.stringify(initial);
  const ids = [...filters.matchAll(/"id":"(db-\d+)"/g)].map((m) => m[1]);
  let resolve!: (answer: Answer) => void;
  const answer = new Promise<Answer>((done) => {
    resolve = done;
  });
  requests.push({ ids, resolve });
  return answer as ReturnType<ReadDriveShareProvenance>;
};

const databases = (count: number, from = 0) =>
  Array.from({ length: count }, (_, index) => ({
    type: 'database' as const,
    id: `db-${from + index}`,
  }));

const page = (ids: string[], shared: string[]) => ({
  user: {
    soup: {
      items: ids.map((id) => ({
        __typename: 'GraphqlSoupDatabase',
        id,
        shareProvenance: shared.includes(id)
          ? { kind: 'TEAM', teamId: 't', teamName: 'Acme' }
          : null,
      })),
    },
  },
});

const settle = () => new Promise((done) => setTimeout(done, 0));

function setup(
  initial: ReturnType<typeof databases>,
  readRows: ReadDriveShareProvenance = read,
  readCached?: ReadCachedDriveShareProvenance
) {
  return createRoot((dispose) => {
    const [enabled, setEnabled] = createSignal(true);
    const [entities, setEntities] = createSignal(initial);
    const source = createDriveShareProvenanceSource({
      enabled,
      entities,
      read: readRows,
      ...(readCached ? { readCached } : {}),
    });
    return { source, setEnabled, setEntities, dispose };
  });
}

afterEach(() => {
  requests.length = 0;
  vi.restoreAllMocks();
});

describe('createDriveShareProvenanceSource', () => {
  it('reads one batch at a time and stops when the tab is left', async () => {
    const view = setup(databases(450));
    await settle();
    expect(requests).toHaveLength(1);
    expect(requests[0]?.ids).toHaveLength(200);

    requests[0]?.resolve({ data: page(requests[0].ids, ['db-1']) });
    await settle();
    expect(requests).toHaveLength(2);
    expect(view.source.get({ type: 'database', id: 'db-1' })?.teamName).toBe(
      'Acme'
    );

    view.setEnabled(false);
    requests[1]?.resolve({ data: page(requests[1].ids, []) });
    await settle();
    expect(requests).toHaveLength(2);
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('reads again a row an errored answer left without an edge', async () => {
    const view = setup(databases(2));
    await settle();
    requests[0]?.resolve({
      data: page(['db-0', 'db-1'], ['db-0']),
      error: new Error('partial'),
    });
    await settle();

    view.setEntities(databases(3));
    await settle();
    expect(requests[1]?.ids.sort()).toEqual(['db-1', 'db-2']);
    view.dispose();
  });

  it('reports a failed read until the list is refreshed', async () => {
    const view = setup(databases(2));
    await settle();
    requests[0]?.resolve({ error: new Error('down') });
    await settle();
    expect(view.source.hasError()).toBe(true);
    expect(view.source.isLoading()).toBe(false);

    view.source.refresh();
    expect(view.source.hasError()).toBe(false);
    await settle();
    requests[1]?.resolve({ data: page(['db-0', 'db-1'], []) });
    await settle();
    expect(view.source.hasError()).toBe(false);
    view.dispose();
  });

  it('reports an error only while a failed row is on screen', async () => {
    const view = setup(databases(2));
    await settle();
    // An errored answer settles only db-0, which carries an edge.
    requests[0]?.resolve({
      data: page(['db-0'], ['db-0']),
      error: new Error('partial'),
    });
    await settle();
    expect(view.source.hasError()).toBe(true);

    // The failed row, db-1, leaves the list.
    view.setEntities(databases(1));
    expect(view.source.hasError()).toBe(false);

    // It comes back and is read again, this time whole.
    view.setEntities(databases(2));
    await settle();
    expect(view.source.isLoading()).toBe(true);
    expect(view.source.hasError()).toBe(false);
    requests[1]?.resolve({ data: page(['db-1'], []) });
    await settle();
    expect(requests[1]?.ids).toEqual(['db-1']);
    expect(view.source.hasError()).toBe(false);
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('reads every row again on refresh', async () => {
    const view = setup(databases(2));
    await settle();
    requests[0]?.resolve({ data: page(['db-0', 'db-1'], []) });
    await settle();

    view.source.refresh();
    await settle();
    expect(requests[1]?.ids.sort()).toEqual(['db-0', 'db-1']);
    view.dispose();
  });
});

describe('createDriveShareProvenanceSource, as the list changes', () => {
  it('skips queued rows the list stopped showing', async () => {
    const view = setup(databases(400));
    await settle();
    view.setEntities(databases(3));
    requests[0]?.resolve({ data: page(requests[0].ids, []) });
    await settle();
    expect(requests).toHaveLength(1);
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('clears a label a whole answer no longer carries', async () => {
    const view = setup(databases(1));
    await settle();
    requests[0]?.resolve({ data: page(['db-0'], ['db-0']) });
    await settle();
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeDefined();

    view.source.refresh();
    await settle();
    requests[1]?.resolve({ data: page(['db-0'], []) });
    await settle();
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeUndefined();
    view.dispose();
  });
});

const teamLabel = (id: string, teamName: string): DriveShareProvenance => ({
  entityType: 'database',
  entityId: id,
  kind: 'team',
  channelId: null,
  channelName: null,
  teamId: 't',
  teamName,
});

describe('createDriveShareProvenanceSource, from the cache', () => {
  it('shows cached answers at once and the server answer when it lands', async () => {
    const view = setup(
      databases(2),
      read,
      async () =>
        new Map([
          ['database:db-0', teamLabel('db-0', 'Cached')],
          ['database:db-1', null],
        ])
    );
    await settle();
    // Both rows have an answer, so nothing waits on the server read.
    expect(view.source.isLoading()).toBe(false);
    expect(view.source.get({ type: 'database', id: 'db-0' })?.teamName).toBe(
      'Cached'
    );
    expect(requests[0]?.ids.sort()).toEqual(['db-0', 'db-1']);

    requests[0]?.resolve({ data: page(['db-0', 'db-1'], ['db-1']) });
    await settle();
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeUndefined();
    expect(view.source.get({ type: 'database', id: 'db-1' })?.teamName).toBe(
      'Acme'
    );
    view.dispose();
  });

  it('keeps a server answer that lands before the cached one', async () => {
    let answerCache!: (
      found: ReadonlyMap<string, DriveShareProvenance | null>
    ) => void;
    const view = setup(
      databases(1),
      read,
      () =>
        new Promise((done) => {
          answerCache = done;
        })
    );
    await settle();
    expect(view.source.isLoading()).toBe(true);
    requests[0]?.resolve({ data: page(['db-0'], []) });
    await settle();
    answerCache(new Map([['database:db-0', teamLabel('db-0', 'Stale')]]));
    await settle();
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeUndefined();
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('waits only on rows the cache has no answer for', async () => {
    const view = setup(
      databases(2),
      read,
      async () => new Map([['database:db-0', null]])
    );
    await settle();
    expect(view.source.isLoading()).toBe(true);
    requests[0]?.resolve({ data: page(['db-0', 'db-1'], []) });
    await settle();
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('keeps answers on screen while a refresh reads the rows again', async () => {
    const view = setup(databases(1));
    await settle();
    requests[0]?.resolve({ data: page(['db-0'], ['db-0']) });
    await settle();

    view.source.refresh();
    await settle();
    expect(requests).toHaveLength(2);
    expect(view.source.isLoading()).toBe(false);
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeDefined();
    view.dispose();
  });
});

describe('graphqlDriveShareProvenanceCacheRead', () => {
  it('reads the named records and answers only those the cache holds', async () => {
    const readRecordsByKeys = vi.fn(async (args: { keys: string[] }) => ({
      revision: 1,
      records: [
        {
          recordKey: 'GraphqlSoupDocument:d-1',
          record: {
            __typename: 'GraphqlSoupDocument',
            id: 'd-1',
            shareProvenance: {
              kind: 'CHANNEL',
              channelId: 'c-1',
              channelName: 'room',
              teamId: null,
              teamName: null,
            },
          },
        },
        {
          recordKey: 'GraphqlSoupProject:p-1',
          record: {
            __typename: 'GraphqlSoupProject',
            id: 'p-1',
            shareProvenance: null,
          },
        },
      ].filter((row) => args.keys.includes(row.recordKey)),
    }));
    const found = await graphqlDriveShareProvenanceCacheRead(
      () => ({ readRecordsByKeys }) as never
    )([
      { type: 'document', id: 'd-1' },
      { type: 'project', id: 'p-1' },
      { type: 'form', id: 'f-1' },
    ]);

    expect(readRecordsByKeys.mock.calls[0]?.[0].keys).toEqual([
      'GraphqlSoupDocument:d-1',
      'GraphqlSoupProject:p-1',
      'GraphqlSoupForm:f-1',
    ]);
    expect(found.get('document:d-1')?.kind).toBe('channel');
    expect(found.get('project:p-1')).toBeNull();
    expect(found.has('form:f-1')).toBe(false);
  });

  it('answers nothing without a cache', async () => {
    const found = await graphqlDriveShareProvenanceCacheRead(() => undefined)([
      { type: 'document', id: 'd-1' },
    ]);
    expect(found.size).toBe(0);
  });
});

describe('createDriveShareProvenanceSource, traces', () => {
  it('reads each batch under the trace that queued it', async () => {
    let asking = 'first';
    let active: string | undefined;
    vi.spyOn(Telemetry, 'captureContext').mockImplementation(() => {
      const trace = asking;
      return {
        run: <T>(work: () => T) => {
          const previous = active;
          active = trace;
          try {
            return work();
          } finally {
            active = previous;
          }
        },
      } as TraceContext;
    });
    const traces: (string | undefined)[] = [];
    const view = setup(databases(1), (initial) => {
      traces.push(active);
      return read(initial);
    });
    await settle();

    asking = 'second';
    view.setEntities(databases(2));
    await settle();
    // The batch runs later, under whatever trace is current then.
    asking = 'third';
    requests[0]?.resolve({ data: page(['db-0'], []) });
    await settle();

    expect(requests[1]?.ids).toEqual(['db-1']);
    expect(traces).toEqual(['first', 'second']);
    view.dispose();
  });
});

describe('graphqlDriveShareProvenanceRead', () => {
  it('asks the network for the named rows', async () => {
    const query = vi.fn(() => ({
      toPromise: () => Promise.resolve({ data: undefined }),
    }));
    const initial = driveShareProvenanceInput([{ type: 'form', id: 'f-1' }]);

    await graphqlDriveShareProvenanceRead(
      () => ({ query }) as unknown as Pick<Client, 'query'>
    )(initial);

    expect(query).toHaveBeenCalledWith(
      DriveSoupShareProvenanceDocument,
      { input: { initial } },
      { requestPolicy: 'network-only' }
    );
  });
});
